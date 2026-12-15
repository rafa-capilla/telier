//! A panel's process, its connection and its shared buffer.

use crate::connections::{ConnectionId, Connections};
use memmap2::MmapMut;
use panel_protocol::{Copied, ToPanel};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use workbench::open::PaneKey;

/// What stopping a panel waits for it to end.
const END_WAIT: Duration = Duration::from_millis(200);

/// The process, which may still be on its way: launching it in a folder that
/// hangs (one of the network) takes as long as the folder.
enum Launched {
    Waiting(Receiver<io::Result<Child>>),
    Running(Child),
    Failed,
}

/// The pixels of a frame, if they fit in a buffer of `bytes`.
fn pixels_within(bytes: usize, width: u32, height: u32) -> Option<usize> {
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    (pixel_count.checked_mul(4)? <= bytes).then_some(pixel_count)
}

/// The file name of a path, to show it.
pub fn file_title(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_string(), |name| name.to_string_lossy().into_owned())
}

/// Who reads a pane: a request of the protocol (`pane.read`), or an OPCP
/// call (`read_pane`), which gets the address of the pane too.
pub enum Reader {
    Request { connection: ConnectionId, request_id: Value },
    Opcp { pane: String, reply: oneshot::Sender<Result<(String, Copied), String>> },
}

impl Reader {
    /// Gives the reader what the pane gave, or why it gave nothing.
    pub fn answer(self, connections: &Connections, read: Result<Copied, String>) {
        match self {
            Reader::Request { connection, request_id } => {
                let reply = read.and_then(|copied| serde_json::to_value(copied).map_err(|error| error.to_string()));
                connections.reply(connection, &request_id, reply);
            }
            Reader::Opcp { pane, reply } => {
                let _ = reply.send(read.map(|copied| (pane, copied)));
            }
        }
    }
}

/// What an OPCP call gets of an operation of a pane: its address and the
/// result, or why it was not done.
pub type Operated = Result<(String, Map<String, Value>), String>;

/// An operation asked of a pane by an OPCP call, that waits for how it
/// went: the address of the pane, and where the call waits.
pub struct WaitingOperation {
    pub pane: String,
    pub reply: oneshot::Sender<Operated>,
}

/// A read of a pane that waits for what its panel gives: who asked, and the
/// types asked.
pub struct WaitingRead {
    pub reader: Reader,
    pub types: Vec<String>,
}

pub struct PanelProcess {
    /// The pane's name, for messages about it.
    pub name: String,
    /// What the pane shows: the file of a text pane, otherwise its kind.
    pub title: String,
    /// Media ranges the panel accepts, as it said in its hello.
    pub accepts: Vec<String>,
    /// Media types the panel gives what it shows in, as it said in its
    /// hello.
    pub gives: Vec<String>,
    /// The reads of this pane that wait for what it gives, by the number
    /// asked with (`pane.give`).
    pub waiting_reads: BTreeMap<u64, WaitingRead>,
    /// The operations asked of this pane that wait for how they went, by
    /// the number asked with (`pane.operate`).
    pub waiting_operations: BTreeMap<u64, WaitingOperation>,
    /// The number of the last read or operation asked of it.
    pub asked: u64,
    /// Requests to open this pane that wait for its hello to be answered.
    pub waiting_requests: Vec<(ConnectionId, Value)>,
    /// The drags, by the pane they come from and its number, whose content
    /// is for this pane once it says hello.
    pub waiting_drags: Vec<(PaneKey, u64)>,
    launched: Option<Launched>,
    /// Its connection to the host, once it said hello.
    pub connection: Option<ConnectionId>,
    /// Messages for the panel before it said hello, sent when it does.
    pub pending_messages: Vec<ToPanel>,
    buffer_path: PathBuf,
    buffer: Option<MmapMut>,
    /// Size the panel drew its last frame at.
    pub frame: Option<(u32, u32)>,
    /// Our own copy of the last frame: the host always paints from here,
    /// never from the shared buffer, which the panel may be rewriting.
    pub frame_copy: Vec<u32>,
    /// The pointer shape the panel asked for over it.
    pub pointer: Option<winit::window::CursorIcon>,
    /// The file the panel shows, and its media type if the panel said.
    pub showing: Option<(PathBuf, Option<String>)>,
    /// What the panel has open, as it last said.
    pub state: Option<String>,
    /// The controls of its bar that are on, as it last said.
    pub controls_on: Vec<String>,
    /// What closing it would lose, as it last said.
    pub losses: Vec<panel_protocol::Loss>,
    /// When it last had the focus, to choose among the panes that take
    /// what another panel opens.
    pub focused_at: Option<std::time::Instant>,
}

impl PanelProcess {
    /// Launches the panel, in `folder` if it is there. `command` already has
    /// the program, its arguments and its environment. With a folder, it is
    /// launched without waiting for it, and what fails is known later, by
    /// [`PanelProcess::has_exited`].
    pub fn spawn(
        name: &str,
        title: String,
        mut command: Command,
        folder: Option<PathBuf>,
        buffer_path: PathBuf,
    ) -> io::Result<Self> {
        crate::consoles::hide(&mut command);
        let launched = match folder {
            None => Launched::Running(command.spawn()?),
            Some(folder) => {
                let (sender, receiver) = channel();
                std::thread::spawn(move || {
                    if folder.is_dir() {
                        command.current_dir(folder);
                    }
                    // Nobody waits for it: the pane was closed meanwhile.
                    if let Err(unsent) = sender.send(command.spawn()) {
                        if let Ok(child) = unsent.0 {
                            end(child);
                        }
                    }
                });
                Launched::Waiting(receiver)
            }
        };
        Ok(Self {
            name: name.to_string(),
            title,
            accepts: Vec::new(),
            gives: Vec::new(),
            waiting_reads: BTreeMap::new(),
            waiting_operations: BTreeMap::new(),
            asked: 0,
            waiting_requests: Vec::new(),
            waiting_drags: Vec::new(),
            launched: Some(launched),
            connection: None,
            pending_messages: Vec::new(),
            buffer_path,
            buffer: None,
            frame: None,
            frame_copy: Vec::new(),
            pointer: None,
            showing: None,
            state: None,
            controls_on: Vec::new(),
            losses: Vec::new(),
            focused_at: None,
        })
    }

    /// The number of its process, if it runs.
    pub fn process_id(&mut self) -> Option<u32> {
        self.take_launched();
        match &self.launched {
            Some(Launched::Running(child)) => Some(child.id()),
            _ => None,
        }
    }

    /// Whether its process has ended, or could not be launched.
    pub fn has_exited(&mut self) -> bool {
        self.take_launched();
        match &mut self.launched {
            Some(Launched::Running(child)) => matches!(child.try_wait(), Ok(Some(_))),
            Some(Launched::Failed) => true,
            Some(Launched::Waiting(_)) | None => false,
        }
    }

    /// Whether the process of a panel that went away fell: it ended by a
    /// signal or with an error, could not be launched, or does not end.
    pub fn has_fallen(&mut self) -> bool {
        self.take_launched();
        let Some(Launched::Running(child)) = &mut self.launched else { return true };
        // Its connection may close a little before it ends.
        let deadline = Instant::now() + END_WAIT;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return !status.success(),
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                Ok(None) | Err(_) => return true,
            }
        }
    }

    /// Takes the process, if it was on its way and arrived.
    fn take_launched(&mut self) {
        let Some(Launched::Waiting(receiver)) = &self.launched else { return };
        self.launched = Some(match receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(child)) => Launched::Running(child),
            Ok(Err(error)) => {
                eprintln!("telier: cannot launch '{}': {error}", self.name);
                Launched::Failed
            }
            Err(TryRecvError::Disconnected) => Launched::Failed,
        });
    }

    pub fn buffer_path(&self) -> &Path {
        &self.buffer_path
    }

    /// Makes the buffer at least `bytes` long. It only grows, so resizing a
    /// panel never needs a new one.
    pub fn ensure_buffer(&mut self, bytes: u64) -> io::Result<()> {
        if self.buffer.as_ref().is_some_and(|buffer| buffer.len() as u64 >= bytes) {
            return Ok(());
        }
        let file =
            std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&self.buffer_path)?;
        file.set_len(bytes)?;
        // SAFETY: the file is ours; the panel writes it only between our
        // pane.frame_done and its pane.frame, and we read it only after
        // pane.frame.
        self.buffer = Some(unsafe { MmapMut::map_mut(&file)? });
        Ok(())
    }

    /// Takes a copy of the frame that the panel just reported.
    pub fn copy_frame(&mut self, width: u32, height: u32) {
        let Some(buffer) = &self.buffer else { return };
        let Some(pixel_count) = pixels_within(buffer.len(), width, height) else {
            eprintln!("telier: ignoring a frame of '{}': {width}×{height} does not fit in its buffer", self.name);
            return;
        };
        // SAFETY: the mapping holds at least pixel_count u32s, page-aligned;
        // the panel is waiting for frame_done, so the buffer does not change
        // meanwhile.
        let pixels = unsafe { std::slice::from_raw_parts(buffer.as_ptr() as *const u32, pixel_count) };
        self.frame_copy.clear();
        self.frame_copy.extend_from_slice(pixels);
        self.frame = Some((width, height));
    }

    /// Stops the process and removes the buffer.
    pub fn stop(&mut self) {
        self.take_launched();
        if let Some(Launched::Running(child)) = self.launched.take() {
            end(child);
        }
        // Windows does not remove a file that is mapped.
        self.buffer = None;
        let _ = std::fs::remove_file(&self.buffer_path);
    }
}

/// Kills a process and waits for it to end, but not for long: one that waits
/// for a disk that hangs only ends when the disk answers.
fn end(mut child: Child) {
    let _ = child.kill();
    let (sender, receiver) = channel::<()>();
    std::thread::spawn(move || {
        let _ = child.wait();
        drop(sender);
    });
    let _ = receiver.recv_timeout(END_WAIT);
}

impl Drop for PanelProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exits(mut process: PanelProcess) -> bool {
        let start = Instant::now();
        while !process.has_exited() {
            if start.elapsed() > Duration::from_secs(10) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }

    fn spawn(program: &str, folder: Option<PathBuf>) -> io::Result<PanelProcess> {
        let buffer = std::env::temp_dir().join(format!("telier-test-{}-none.buf", std::process::id()));
        let mut command = Command::new(program);
        command.arg("--version").stdout(std::process::Stdio::null());
        PanelProcess::spawn("test", "test".into(), command, folder, buffer)
    }

    #[test]
    fn a_frame_that_does_not_fit() {
        assert_eq!(pixels_within(24, 2, 3), Some(6));
        assert_eq!(pixels_within(23, 2, 3), None);
        assert_eq!(pixels_within(24, 0, 3), Some(0));
        // Its bytes are more than a number can say.
        assert_eq!(pixels_within(24, 1 << 31, 1 << 31), None);
        assert_eq!(pixels_within(24, u32::MAX, u32::MAX), None);
    }

    // Its programs are those of Unix.
    #[cfg(unix)]
    #[test]
    fn a_process_that_falls_and_one_that_ends_well() {
        let mut well = spawn("true", None).expect("launched");
        assert!(!well.has_fallen());
        let mut badly = spawn("false", None).expect("launched");
        assert!(badly.has_fallen());
        let mut killed = spawn("yes", None).expect("launched");
        if let Some(Launched::Running(child)) = &mut killed.launched {
            child.kill().expect("killed");
        }
        assert!(killed.has_fallen());
    }

    #[test]
    fn a_program_that_is_not_there() {
        assert!(spawn("telier-there-is-no-such-program", None).is_err());
        // With a folder, it is known later.
        let process = spawn("telier-there-is-no-such-program", Some(std::env::temp_dir()));
        assert!(exits(process.expect("on its way")));
    }

    #[test]
    fn a_program_that_ends_with_a_folder_or_without_it_there() {
        let cargo = env!("CARGO");
        assert!(exits(spawn(cargo, Some(std::env::temp_dir())).expect("on its way")));
        assert!(exits(spawn(cargo, Some("/there/is/no/such/folder".into())).expect("on its way")));
    }
}
