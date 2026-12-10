//! The program in a PTY (portable-pty): launched with the terminal's
//! variables, read by a thread of its own that wakes the panel and, at the
//! end, waits for it to know how it ended. Another thread looks every
//! [`RUNNING_LOOK`] whether something other than the program runs in front
//! (a command its shell runs), and wakes the panel when that changes: on
//! Unix, the process group the PTY has in front; on Windows, which has no
//! such thing, a process the program started.

use crate::command::Program;
use crate::shell;
use panel_toolkit::Waker;
use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use terminal_core::engine::Reply;
use terminal_core::session::{Exit, Pty};

/// Where the program reads: the engine's replies go here too, so it is
/// shared, and each program launched puts its own in it.
pub type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

/// A writer with no program behind it yet.
pub fn writer() -> Writer {
    Arc::new(Mutex::new(Box::new(std::io::sink())))
}

/// How long what a program wrote last has to arrive once it ended.
#[cfg(windows)]
const LAST_OUTPUT_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

/// How often the PTY is looked at for what runs in front.
const RUNNING_LOOK: Duration = Duration::from_secs(1);

/// The PTY's own side, shared with the thread that looks what runs in it.
type Master = Arc<Mutex<Box<dyn MasterPty + Send>>>;

/// What a program starts with besides the terminal's variables: its folder
/// (the panel's if none) and more variables.
#[derive(Default)]
pub struct Launch {
    pub folder: Option<PathBuf>,
    pub variables: Vec<(String, String)>,
}

pub struct ShellPty {
    master: Master,
    writer: Writer,
    /// Ends the program if the PTY goes while it runs (its tab is closed):
    /// the thread that reads it keeps its side open.
    killer: Option<Box<dyn ChildKiller + Send + Sync>>,
    output: ShellOutput,
    /// The program's process, if it started and the system says.
    pub process: Option<u32>,
    /// The words for the shell to run, kept until the program goes.
    _words_file: Option<shell_integration::WordsFile>,
}

impl Drop for ShellPty {
    fn drop(&mut self) {
        if let Some(killer) = self.killer.as_mut().filter(|_| !self.output.ended.load(Ordering::Acquire)) {
            let _ = killer.kill();
        }
    }
}

/// What the program wrote since the last look, how it ended, and what
/// runs in front of it.
#[derive(Clone, Default)]
pub struct ShellOutput {
    taken: Arc<Mutex<(Vec<u8>, Option<Exit>)>>,
    ended: Arc<AtomicBool>,
    running: Arc<Mutex<Option<String>>>,
}

impl ShellOutput {
    /// The name of what runs in front of the program, as a command its
    /// shell runs, if anything does.
    pub fn running(&self) -> Option<String> {
        self.running.lock().unwrap().clone()
    }

    /// The bytes written, and how the program ended, since the last call.
    pub fn take(&self) -> (Vec<u8>, Option<Exit>) {
        std::mem::take(&mut *self.taken.lock().unwrap())
    }

    fn end(&self, exit: Exit, waker: &Waker) {
        self.ended.store(true, Ordering::Release);
        self.taken.lock().unwrap().1 = Some(exit);
        waker.wake();
    }
}

impl ShellPty {
    /// Launches `program` as `launch` says, with the `telier` CLI in its
    /// `PATH`, makes `writer` reach it, and starts reading it.
    pub fn launch(waker: Waker, program: &Program, writer: &Writer, launch: &Launch) -> (ShellPty, ShellOutput) {
        let pair = native_pty_system()
            .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
            .expect("cannot open a PTY");
        let in_shell = match program {
            Program::InShell(words) => shell_integration::run_at_first_prompt(&shell::program(), words),
            _ => None,
        };
        let mut command = match (program, &in_shell) {
            (_, Some(start)) => {
                let mut command = CommandBuilder::new(shell::program());
                command.args(&start.arguments);
                start.variables.iter().for_each(|(name, value)| command.env(name, value));
                command
            }
            (Program::Shell, None) => CommandBuilder::new(shell::program()),
            (Program::Command(words) | Program::InShell(words), None) => {
                CommandBuilder::from_argv(words.iter().map(Into::into).collect())
            }
            (Program::Line(line), None) => {
                let mut command = CommandBuilder::new(shell::program());
                command.args([shell::LINE_ARGUMENT, line]);
                command
            }
        };
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        let mut path = std::env::var("PATH").unwrap_or_default();
        if let Some(folder) =
            std::env::current_exe().ok().and_then(|executable| executable.parent().map(|folder| folder.to_path_buf()))
        {
            let folders = std::iter::once(folder).chain(std::env::split_paths(&path));
            if let Some(joined) = std::env::join_paths(folders).ok().and_then(|joined| joined.into_string().ok()) {
                path = joined;
            }
        }
        command.env("PATH", &path);
        launch.variables.iter().for_each(|(name, value)| command.env(name, value));
        if let Some(working_folder) = launch.folder.clone().or_else(|| std::env::current_dir().ok()) {
            command.cwd(working_folder);
        }
        let child = match (program, &in_shell) {
            (Program::Command(words) | Program::InShell(words), None) if !shell::is_findable(&words[0], &path) => {
                Err("command not found".to_string())
            }
            _ => pair.slave.spawn_command(command).map_err(|error| error.to_string()),
        };
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().expect("PTY reader");
        *writer.lock().unwrap() = pair.master.take_writer().expect("PTY writer");
        let output = ShellOutput::default();
        let shown = program.shown();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                let exit = Exit { program: shown, code: 127, signal: None, error: Some(error) };
                output.end(exit, &waker);
                let pty = ShellPty {
                    master: Arc::new(Mutex::new(pair.master)),
                    writer: writer.clone(),
                    killer: None,
                    output: output.clone(),
                    process: None,
                    _words_file: None,
                };
                return (pty, output);
            }
        };
        let killer = Some(child.clone_killer());
        let waker_for_looking = waker.clone();
        let process = child.process_id();
        let shared = output.clone();
        // On Windows the PTY stays open when the program ends, so its end is
        // waited for apart, and what it wrote last is given a moment.
        #[cfg(windows)]
        {
            let (output, waker) = (output.clone(), waker.clone());
            std::thread::spawn(move || {
                let exit = exit_of(child.as_mut(), shown);
                std::thread::sleep(LAST_OUTPUT_WAIT);
                output.end(exit, &waker);
            });
        }
        std::thread::spawn(move || {
            let mut buffer = [0u8; 65536];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        shared.taken.lock().unwrap().0.extend_from_slice(&buffer[..count]);
                        waker.wake();
                    }
                }
            }
            #[cfg(not(windows))]
            shared.end(exit_of(child.as_mut(), shown), &waker);
        });
        let words_file = in_shell.map(|start| start.words_file);
        let master = Arc::new(Mutex::new(pair.master));
        if let Some(process) = process {
            look_what_runs(Arc::downgrade(&master), process, output.clone(), waker_for_looking);
        }
        let pty = ShellPty {
            master,
            writer: writer.clone(),
            killer,
            output: output.clone(),
            process,
            _words_file: words_file,
        };
        (pty, output)
    }

    /// Where the engine writes its replies to the program.
    pub fn reply(&self) -> Reply {
        let writer = self.writer.clone();
        Box::new(move |bytes: &[u8]| write_all(&writer, bytes))
    }
}

impl Pty for ShellPty {
    fn write(&mut self, bytes: &[u8]) {
        write_all(&self.writer, bytes);
    }

    fn resize(&mut self, columns: u16, rows: u16, width_in_pixels: u16, height_in_pixels: u16) {
        let size = PtySize { rows, cols: columns, pixel_width: width_in_pixels, pixel_height: height_in_pixels };
        if let Err(error) = self.master.lock().unwrap().resize(size) {
            eprintln!("telier-terminal: cannot resize the PTY: {error}");
        }
    }
}

/// Looks every [`RUNNING_LOOK`], while the PTY is there and `program`
/// runs, the name of what runs in front of it ([`in_front`]).
fn look_what_runs(
    master: std::sync::Weak<Mutex<Box<dyn MasterPty + Send>>>,
    program: u32,
    output: ShellOutput,
    waker: Waker,
) {
    std::thread::spawn(move || loop {
        std::thread::sleep(RUNNING_LOOK);
        let Some(master) = master.upgrade() else { break };
        let ended = output.ended.load(Ordering::Acquire);
        let running = if ended { None } else { in_front(master.lock().unwrap().as_ref(), program) };
        drop(master);
        let mut shared = output.running.lock().unwrap();
        if *shared != running {
            *shared = running;
            drop(shared);
            waker.wake();
        }
        if ended {
            break;
        }
    });
}

/// What runs in front of `program` in the PTY, when the process group in
/// front is not its own: by the name of its leader.
#[cfg(unix)]
fn in_front(master: &(dyn MasterPty + Send), program: u32) -> Option<String> {
    let leader = u32::try_from(master.process_group_leader()?).ok().filter(|&leader| leader != program)?;
    Some(process_name(leader).unwrap_or_else(|| "a program".to_string()))
}

/// What runs in front of `program`: the first process it started, by the
/// name of its executable.
#[cfg(windows)]
fn in_front(_master: &(dyn MasterPty + Send), program: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    // SAFETY: a snapshot of the processes, closed below; nothing else is
    // given to it.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: an entry of plain data, all zeros but its size, as the calls
    // below ask.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut found = None;
    // SAFETY: the snapshot is open and the entry has its size set.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32ParentProcessID == program {
            let length = entry.szExeFile.iter().position(|&unit| unit == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
            let stem = name.len() - if name.to_lowercase().ends_with(".exe") { 4 } else { 0 };
            found = Some(name[..stem].to_string());
            break;
        }
        // SAFETY: as for the first.
        more = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    // SAFETY: the snapshot was opened above and is not used after.
    unsafe { CloseHandle(snapshot) };
    found
}

/// The name of a process, as the system gives it.
#[cfg(target_os = "linux")]
fn process_name(process: u32) -> Option<String> {
    let name = std::fs::read_to_string(format!("/proc/{process}/comm")).ok()?;
    Some(name.trim_end().to_string()).filter(|name| !name.is_empty())
}

#[cfg(all(unix, not(target_os = "linux")))]
fn process_name(_process: u32) -> Option<String> {
    None
}

/// How the program ended, once its side of the PTY has closed.
fn exit_of(child: &mut (dyn Child + Send + Sync), program: String) -> Exit {
    match child.wait() {
        Ok(status) => {
            Exit { program, code: status.exit_code(), signal: status.signal().map(str::to_string), error: None }
        }
        Err(error) => {
            eprintln!("telier-terminal: cannot wait for {program}: {error}");
            Exit { program, code: 1, signal: None, error: None }
        }
    }
}

fn write_all(writer: &Writer, bytes: &[u8]) {
    if let Ok(mut guard) = writer.lock() {
        let _ = guard.write_all(bytes);
    }
}
