//! Bringing programs back: each program that a tab starts gets a
//! [`Resumer`] (its token in its variables), which keeps how the program
//! said it can come back (OSC 7577, see `program-resume`). The panel keeps
//! that, with its tabs, in what it has open (`pane.state`), and when the
//! pane opens again each tab runs it again, as a job of the user's shell if
//! it ran as one. Its record is spent then: the program reports again when
//! it starts well, and a program that fails is not run again.

use crate::command::Program;
use crate::pty::{Launch, ShellOutput, ShellPty, Writer};
use panel_toolkit::Waker;
use program_resume::{Resume, Resumer};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What the panel keeps of its tabs.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub tabs: Vec<KeptTab>,
    /// The one in front.
    pub front: usize,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptTab {
    /// How to bring back what ran in it, if it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<Resume>,
}

/// Launches `program` in a PTY in `folder` (the panel's if none), with a
/// [`Resumer`] for it where the system has one.
pub fn launch(
    waker: Waker,
    program: &Program,
    writer: &Writer,
    folder: Option<PathBuf>,
) -> (ShellPty, ShellOutput, Option<Resumer>) {
    let mut resumer = Resumer::new();
    let variables = resumer
        .iter()
        .map(|resumer| {
            let (name, value) = resumer.variable();
            (name.to_string(), value.to_string())
        })
        .collect();
    let (pty, output) = ShellPty::launch(waker, program, writer, &Launch { folder, variables });
    match (resumer.as_mut(), pty.process) {
        (Some(resumer), Some(process)) => resumer.started(process),
        _ => resumer = None,
    }
    (pty, output, resumer)
}

/// What to keep of the tabs, given how to bring back what runs in each:
/// nothing for a single tab with nothing to bring back.
pub fn state(resumes: Vec<Option<Resume>>, front: usize) -> Option<String> {
    if resumes.len() < 2 && resumes.iter().all(Option::is_none) {
        return None;
    }
    let kept = Kept { tabs: resumes.into_iter().map(|resume| KeptTab { resume }).collect(), front };
    serde_json::to_string(&kept).map_err(|error| eprintln!("telier-terminal: cannot keep the tabs: {error}")).ok()
}

/// The tabs kept in `state`, if it is understood.
pub fn kept(state: &str) -> Option<Kept> {
    serde_json::from_str(state).map_err(|error| eprintln!("telier-terminal: forgetting the tabs kept: {error}")).ok()
}

/// What each kept tab runs when the pane opens again, and where: its
/// program if it may run again as `user` (with `exists` telling whether a
/// folder is still there), or else the pane's own program (`first`) in the
/// first tab and a shell in the others.
pub fn reopened(
    kept: &Kept,
    first: &Program,
    user: Option<u32>,
    exists: impl Fn(&Path) -> bool,
) -> Vec<(Program, Option<PathBuf>)> {
    let resumable = |resume: &&Resume| user.is_some_and(|user| resume.resumable(user, &exists));
    let reopened = kept.tabs.iter().enumerate().map(|(index, tab)| match tab.resume.as_ref().filter(resumable) {
        Some(resume) => {
            let words = resume.words.clone();
            let program = if resume.in_shell { Program::InShell(words) } else { Program::Command(words) };
            (program, resume.folder.clone().filter(|folder| exists(folder)))
        }
        None if index == 0 => (first.clone(), None),
        None => (Program::Shell, None),
    });
    reopened.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resume(words: &str, folder: &str, in_shell: bool) -> Resume {
        Resume {
            words: words.split(' ').map(str::to_string).collect(),
            folder: Some(PathBuf::from(folder)),
            folder_reported: true,
            in_shell,
            user: 1000,
        }
    }

    fn kept(resumes: Vec<Option<Resume>>) -> Kept {
        Kept { tabs: resumes.into_iter().map(|resume| KeptTab { resume }).collect(), front: 0 }
    }

    #[test]
    fn a_lone_tab_with_nothing_to_bring_back_keeps_nothing() {
        assert_eq!(state(vec![None], 0), None);
        let text = state(vec![None, Some(resume("claude --resume id", "/p", true))], 1).unwrap();
        assert_eq!(
            super::kept(&text).unwrap(),
            Kept { front: 1, ..kept(vec![None, Some(resume("claude --resume id", "/p", true))]) }
        );
    }

    #[test]
    fn each_tab_runs_its_program_in_its_shell_or_as_the_first_program() {
        let tabs = kept(vec![Some(resume("htop", "/p", false)), Some(resume("claude --resume id", "/q", true)), None]);
        let first = Program::Command(vec!["htop".into()]);
        let words = |line: &str| line.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert_eq!(
            reopened(&tabs, &first, Some(1000), |_| true),
            [
                (Program::Command(words("htop")), Some(PathBuf::from("/p"))),
                (Program::InShell(words("claude --resume id")), Some(PathBuf::from("/q"))),
                (Program::Shell, None),
            ]
        );
    }

    #[test]
    fn nothing_runs_again_for_another_user_or_in_a_folder_that_went() {
        let tabs = kept(vec![Some(resume("make deploy", "/gone", true)), Some(resume("claude", "/p", true))]);
        let first = Program::Shell;
        let shells = [(Program::Shell, None), (Program::Shell, None)];
        assert_eq!(reopened(&tabs, &first, Some(1001), |_| true), shells);
        assert_eq!(reopened(&tabs, &first, None, |_| true), shells);
        assert_eq!(reopened(&tabs, &first, Some(1000), |_| false), shells);
    }
}
