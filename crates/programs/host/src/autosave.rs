//! Saving as things change: after each batch of events, whatever should be
//! on disk (each project open, each loose workspace with a file, and the
//! session) is compared with what was last written, and what changed is
//! written, at most every [`SAVE_EVERY`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use workbench::open::Workbench;
use workbench::saved::Session;
use workbench::snapshot::ToSave;
use workbench_files::FileKind;

/// How often, at most, changes are written to disk.
const SAVE_EVERY: Duration = Duration::from_millis(300);

pub struct AutoSave {
    /// What each file was last saved with.
    written: HashMap<PathBuf, String>,
    last_write: Instant,
    /// Whether the session saved is this window's: it opened it, or wrote
    /// it since.
    pub session_is_ours: bool,
    /// The session as it was when taken as written, whichever panes had the
    /// focus.
    session_apart_from_focus: Session,
}

/// What the window loop does after saving: wait for events, or also until
/// it is time to write what changed.
pub enum NextSave {
    Nothing,
    WriteAt(Instant),
}

fn session_text(workbench: &Workbench) -> String {
    workbench_files::to_toml(&workbench.session()).unwrap_or_else(|error| {
        eprintln!("telier: {error}");
        String::new()
    })
}

/// The files of what is open, with the text they should have.
fn files_wanted(workbench: &Workbench) -> Vec<(PathBuf, String)> {
    workbench
        .to_save()
        .into_iter()
        .filter_map(|to_save| {
            let (kind, name, text) = match &to_save {
                ToSave::Project(project) => (FileKind::Project, &project.name, workbench_files::to_toml(project)),
                ToSave::LooseWorkspace(file, workspace) => {
                    (FileKind::Workspace, file, workbench_files::to_toml(workspace))
                }
            };
            let text = text.map_err(|error| eprintln!("telier: {error}")).ok()?;
            Some((kind.path(name).ok()?, text))
        })
        .collect()
}

impl AutoSave {
    pub fn new() -> Self {
        Self {
            written: HashMap::new(),
            last_write: Instant::now(),
            session_is_ours: false,
            session_apart_from_focus: Session::default(),
        }
    }

    /// What changed since it was last written.
    fn unsaved(&self, workbench: &Workbench) -> Vec<(PathBuf, String)> {
        let mut all = files_wanted(workbench);
        if !self.session_is_written(workbench) {
            all.extend(workbench_files::session_path().map(|path| (path, session_text(workbench))));
        }
        all.into_iter().filter(|(path, text)| self.written.get(path) != Some(text)).collect()
    }

    /// Takes the files of what is open as already written: for what was
    /// just read from them. The session is not one of them.
    pub fn take_files_as_written(&mut self, workbench: &Workbench) {
        self.written.extend(files_wanted(workbench));
    }

    /// Takes the session as already written: the window writes it when it
    /// changes what is open, not for opening it, since another window may
    /// have written it since.
    pub fn take_session_as_written(&mut self, workbench: &Workbench) {
        if let Some(path) = workbench_files::session_path() {
            self.written.insert(path, session_text(workbench));
        }
        self.session_apart_from_focus = workbench.session().without_focus();
    }

    /// Whether the session is as it was written. Moving the focus is no
    /// change in a window whose session is not the one saved: it would
    /// overwrite the other's.
    pub fn session_is_written(&self, workbench: &Workbench) -> bool {
        workbench_files::session_path().is_none_or(|path| match (self.written.get(&path), self.session_is_ours) {
            (Some(_), false) => self.session_apart_from_focus == workbench.session().without_focus(),
            (written, _) => written == Some(&session_text(workbench)),
        })
    }

    /// Writes now whatever changed.
    pub fn write_now(&mut self, workbench: &Workbench) {
        for (path, text) in self.unsaved(workbench) {
            match workbench_files::write_file(&path, &text) {
                Ok(()) => {
                    self.session_is_ours |= workbench_files::session_path().as_ref() == Some(&path);
                    self.written.insert(path, text);
                }
                Err(error) => eprintln!("telier: {error}"),
            }
        }
        self.last_write = Instant::now();
    }

    /// Writes what changed if it is time; otherwise says when it will be,
    /// so that dragging a divider does not write on each step and the last
    /// change is always written.
    pub fn write_when_due(&mut self, workbench: &Workbench) -> NextSave {
        if self.unsaved(workbench).is_empty() {
            return NextSave::Nothing;
        }
        let due = self.last_write + SAVE_EVERY;
        if Instant::now() < due {
            return NextSave::WriteAt(due);
        }
        self.write_now(workbench);
        NextSave::Nothing
    }
}
