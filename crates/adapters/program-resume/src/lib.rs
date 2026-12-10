//! The Program Resume Protocol (OSC 7577) on a terminal's side: a program
//! tells the terminal how to bring it back (its words and its folder),
//! signed with a token that only the terminal's programs have, and the
//! terminal keeps it while the program runs, to run it again when it opens
//! after being closed. The checks and records are the `osc7577` crate's;
//! here, what a terminal adds to them: the token for each program it
//! starts, what it keeps of the record ([`Resume`]), and when it may run it
//! again. Who runs each process, and which one started it, is asked of the
//! system in [`processes`]; where it cannot be asked, there is no
//! [`Resumer`].
//!
//! The protocol: <https://www.superlogical.com/rex/docs/build/program-resume>

mod processes;

use osc7577::{ActiveRecord, ProcessInspector, Tracker, TOKEN_ENV};
use processes::Processes;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// How an OSC sequence of the protocol starts, after `ESC ]`.
const PREFIX: &[u8] = b"7577;";

/// How to bring a program back, as the terminal keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resume {
    /// The program and its arguments, each one argument.
    pub words: Vec<String>,
    /// Where it ran: the folder it reported, or else the one it was in.
    pub folder: Option<PathBuf>,
    /// Whether `folder` is the one it reported, which must still be there
    /// to bring it back.
    pub folder_reported: bool,
    /// Whether it ran as a job of the user's shell, rather than as the
    /// terminal's own program.
    pub in_shell: bool,
    /// The user it ran as, the only one it may run as again.
    pub user: u32,
}

impl Resume {
    /// Whether it may run again as `user`, with `exists` telling whether a
    /// folder is still there.
    pub fn resumable(&self, user: u32, exists: impl Fn(&Path) -> bool) -> bool {
        let folder_gone = self.folder_reported && !self.folder.as_deref().is_some_and(exists);
        self.user == user && !folder_gone
    }

    fn from_record(record: &ActiveRecord, user: u32) -> Resume {
        let folder_reported = record.cwd.is_some();
        Resume {
            words: record.argv.clone(),
            folder: record.cwd.clone().or_else(|| processes::folder(record.pid)),
            folder_reported,
            in_shell: record.in_shell,
            user,
        }
    }
}

/// The user this program runs as, where the system says.
pub fn current_user() -> Option<u32> {
    processes::current_user()
}

/// What the programs started in a terminal report, until another starts.
pub struct Resumer {
    token: String,
    user: u32,
    tracker: Option<Tracker>,
    resume: Option<Resume>,
}

impl Resumer {
    /// For a program about to start; `None` where the system cannot say who
    /// runs a process, or there is no token.
    pub fn new() -> Option<Resumer> {
        let user = current_user()?;
        let token = osc7577::generate_token().map_err(|error| eprintln!("telier: no OSC 7577 token: {error}")).ok()?;
        Some(Resumer { token, user, tracker: None, resume: None })
    }

    /// The variable to give the program: that it may report, and the token
    /// to sign with.
    pub fn variable(&self) -> (&'static str, &str) {
        (TOKEN_ENV, &self.token)
    }

    /// The program started, as process `program`.
    pub fn started(&mut self, program: u32) {
        self.tracker = Some(Tracker::new(program, self.user));
    }

    /// An OSC sequence that the terminal does not know: what is between
    /// `ESC ]` and its end. Returns whether [`Resumer::resume`] changed.
    pub fn sequence(&mut self, sequence: &[u8]) -> bool {
        let (Some(payload), Some(tracker)) = (sequence.strip_prefix(PREFIX), self.tracker.as_mut()) else {
            return false;
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
        tracker.apply_payload(payload, &self.token, now, &Processes) && self.refresh()
    }

    /// Forgets what programs that ended reported, a moment after they end
    /// (so that a window closing keeps it); to be called now and then.
    /// Returns whether [`Resumer::resume`] changed.
    pub fn forget_ended(&mut self) -> bool {
        let Some(tracker) = self.tracker.as_mut().filter(|tracker| !tracker.is_empty()) else { return false };
        tracker.reap_exited(Instant::now(), &Processes) && self.refresh()
    }

    /// Whether a program that reported has ended and is not forgotten yet:
    /// [`Resumer::forget_ended`] has more to do in a moment.
    pub fn ending(&self) -> bool {
        self.tracker
            .iter()
            .flat_map(Tracker::iter)
            .any(|record| Processes.started(record.pid).as_deref() != Some(record.started.as_str()))
    }

    /// How to bring back the program that matters most of those that
    /// reported: one that started the others before them.
    pub fn resume(&self) -> Option<&Resume> {
        self.resume.as_ref()
    }

    fn refresh(&mut self) -> bool {
        let now = self
            .tracker
            .as_ref()
            .and_then(|tracker| tracker.preferred(&Processes))
            .map(|record| Resume::from_record(record, self.user));
        let changed = now != self.resume;
        self.resume = now;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resume(folder: Option<&str>, folder_reported: bool) -> Resume {
        let folder = folder.map(PathBuf::from);
        Resume { words: vec!["claude".into()], folder, folder_reported, in_shell: true, user: 1000 }
    }

    #[test]
    fn only_the_same_user_and_never_in_a_reported_folder_that_went() {
        let there = |_: &Path| true;
        let gone = |_: &Path| false;
        assert!(resume(Some("/p"), true).resumable(1000, there));
        assert!(!resume(Some("/p"), true).resumable(1001, there));
        assert!(!resume(Some("/p"), true).resumable(1000, gone));
        assert!(resume(Some("/p"), false).resumable(1000, gone));
        assert!(resume(None, false).resumable(1000, gone));
    }

    #[test]
    fn kept_as_text_and_read_back() {
        let kept = resume(Some("/p"), true);
        let text = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Resume>(&text).unwrap(), kept);
    }

    /// As root nothing is kept, as the protocol asks (the build container
    /// runs the tests as root); as anyone else, what is signed with the
    /// token.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_signed_report_of_its_own_program_is_kept_unless_root_and_another_token_never() {
        let mut resumer = Resumer::new().expect("the user is known");
        let program = std::process::id();
        resumer.started(program);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let words = ["claude", "--resume", "id"];
        let token = resumer.token.clone();
        let report = |token: &str| osc7577::format_report(program, now, words, Some("/tmp"), token).unwrap();
        let payload = |report: &str| report.as_bytes()[2..report.len() - 2].to_vec();
        assert!(!resumer.sequence(&payload(&report("another-token-of-the-right-size"))));
        assert!(resumer.resume().is_none());
        let root = current_user() == Some(0);
        assert_eq!(resumer.sequence(&payload(&report(&token))), !root);
        assert!(!resumer.sequence(b"0;a title"));
        if root {
            assert!(resumer.resume().is_none());
            return;
        }
        assert!(!resumer.ending());
        let kept = resumer.resume().unwrap();
        assert_eq!(kept.words, words);
        assert_eq!(kept.folder.as_deref(), Some(Path::new("/tmp")));
        assert!(kept.folder_reported);
        assert!(!kept.in_shell);
    }
}
