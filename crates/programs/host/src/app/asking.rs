//! What closing asks first, in an alert over the window. A loose workspace
//! with no name given by the user keeps its file only if the user says so,
//! so that the numbered ones do not pile up. What a panel would lose
//! (`pane.losing`) is not lost without asking: closing for good a pane, a
//! workspace or the loose workspaces loses all of it; closing a project or
//! the window keeps what the panes have open, to open again, so it only
//! loses the programs running that do not come back.

use super::App;
use crate::alert::{self, Alert, AlertAnswer, AlertButton, AlertKey, AlertPlace};
use crate::commands::{Answers, Closing, HostCommand};
use panel_protocol::Loss;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use workbench::commands::{Command as WorkbenchCommand, PaneCommand, TabCommand};
use workbench::geometry::Rect;
use workbench::open::{OpenWorkspace, PaneKey, WorkspacePlace};
use workbench_files::FileKind;

fn panes_of(workspace: &OpenWorkspace) -> Vec<PaneKey> {
    let mut panes = workspace.tiling.leaves();
    panes.extend(workspace.floats.iter().map(|float| float.key));
    panes
}

impl App {
    /// What the panes that `closing` closes would lose, each with its pane.
    pub(super) fn lost_by(&self, closing: &Closing) -> Vec<(PaneKey, Loss)> {
        let (closed, for_good) = match closing {
            Closing::Workbench(WorkbenchCommand::Pane(PaneCommand::Close(key))) => (vec![*key], true),
            Closing::Workbench(WorkbenchCommand::Tabs(TabCommand::CloseWorkspace(place))) => {
                (self.workbench.workspace_at(*place).map(panes_of).unwrap_or_default(), true)
            }
            // A project is kept as it is; the workspaces without one go.
            Closing::Workbench(WorkbenchCommand::Tabs(TabCommand::CloseGroup(index))) => {
                match self.workbench.groups().get(*index) {
                    Some(group) => (group.workspaces.iter().flat_map(panes_of).collect(), group.is_loose()),
                    None => (Vec::new(), true),
                }
            }
            Closing::Workbench(_) => (Vec::new(), true),
            Closing::Quit => (self.panels.iter().map(|(key, _)| key).collect(), false),
        };
        let mut lost = Vec::new();
        for key in closed {
            let losses = self.panels.get(key).map(|process| process.losses.as_slice()).unwrap_or_default();
            let losses = losses.iter().filter(|loss| for_good || loss.lost_when_kept());
            lost.extend(losses.map(|loss| (key, loss.clone())));
        }
        lost
    }

    /// Asks before `command` whether the loose workspaces of `unnamed`
    /// keep their files.
    pub(super) fn ask_keep_or_discard(
        &mut self,
        command: WorkbenchCommand,
        answers: Answers,
        unnamed: &[WorkspacePlace],
    ) {
        let names: Vec<&str> = unnamed
            .iter()
            .filter_map(|place| self.workbench.workspace_at(*place).map(|workspace| workspace.name.as_str()))
            .collect();
        let (title, detail) = match names.as_slice() {
            [one] => (format!("Keep workspace «{one}»?"), "Discarding removes its file."),
            _ => (format!("Keep the {} workspaces without a name?", names.len()), "Discarding removes their files."),
        };
        let answer = |label: &str, discard: bool| AlertButton {
            label: label.into(),
            action: Some(
                HostCommand::Answered(
                    Closing::Workbench(command.clone()),
                    Answers { discard_unnamed: Some(discard), ..answers },
                )
                .into(),
            ),
        };
        let buttons = vec![answer("Discard", true), answer("Keep", false)];
        self.ask(Alert::new(title, detail.into(), buttons));
    }

    /// Asks before `closing`, which would lose `lost`. Gives what it asks.
    pub(super) fn ask_before_closing(
        &mut self,
        closing: Closing,
        answers: Answers,
        lost: &[(PaneKey, Loss)],
    ) -> String {
        let titled: Vec<(String, Loss)> = lost
            .iter()
            .map(|(key, loss)| {
                (self.panels.get(*key).map(|process| process.title.clone()).unwrap_or_default(), loss.clone())
            })
            .collect();
        let question = question(&titled, closing == Closing::Quit);
        let action = Some(HostCommand::Answered(closing, Answers { lose: true, ..answers }).into());
        let buttons = vec![AlertButton { label: question.answer.into(), action }];
        self.ask(Alert::new(question.title.clone(), question.detail, buttons));
        question.title
    }

    /// Asks for the panel of `key`, as closing it does, before it closes
    /// `what`, which would lose `losses`; closing anyway answers it with
    /// `tag`.
    pub(super) fn ask_for_panel(&mut self, key: PaneKey, what: &str, losses: &[Loss], tag: String) {
        let titled: Vec<(String, Loss)> = losses.iter().map(|loss| (what.to_string(), loss.clone())).collect();
        let question = question(&titled, false);
        let action = Some(HostCommand::AnswerPanel(key, tag).into());
        let buttons = vec![AlertButton { label: question.answer.into(), action }];
        self.ask(Alert::new(question.title, question.detail, buttons));
    }

    /// Asks whether `sender` may do `operation`, and answers with `reply`.
    /// While the window asks something else, it is not allowed.
    pub(super) fn ask_permission(&mut self, sender: &str, operation: &str, reply: tokio::sync::oneshot::Sender<bool>) {
        if self.alert.is_some() {
            let _ = reply.send(false);
            return;
        }
        let title = format!("Allow {sender} to {}?", operation.to_lowercase());
        let detail = "Confined or unknown; asked once while telier runs.";
        let buttons = vec![AlertButton { label: "Allow".into(), action: Some(HostCommand::Permit.into()) }];
        self.ask(Alert::new(title, detail.into(), buttons));
        self.permission = Some(reply);
    }

    /// Shows `alert` over everything, instead of a menu. A question about
    /// a permission that it replaces is answered no.
    fn ask(&mut self, alert: Alert) {
        if let Some(reply) = self.permission.take() {
            let _ = reply.send(false);
        }
        self.close_menu();
        self.alert = Some(alert);
        self.redraw();
    }

    /// Where the parts of the alert go in the window.
    pub(super) fn alert_place(&self) -> Option<AlertPlace> {
        let alert = self.alert.as_ref()?;
        let (width, height) = self.chrome.size;
        let scale = self.chrome.scale;
        let size = |logical: f64| (logical * scale).round() as u32;
        let area = Rect { x: 0, y: 0, width, height };
        Some(alert::place(area, alert.buttons.len(), size(32.0), size(460.0), size(150.0)))
    }

    /// A key while the alert is open.
    pub(super) fn alert_key(&mut self, key: &Key, event_loop: &ActiveEventLoop) {
        let shift = self.modifiers.shift_key();
        let key = match key {
            Key::Named(NamedKey::Escape) => AlertKey::Cancel,
            Key::Named(NamedKey::Enter | NamedKey::Space) => AlertKey::Press,
            Key::Named(NamedKey::Tab) if shift => AlertKey::Previous,
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) => AlertKey::Previous,
            Key::Named(NamedKey::Tab | NamedKey::ArrowRight | NamedKey::ArrowDown) => AlertKey::Next,
            _ => return,
        };
        let Some(alert) = &mut self.alert else { return };
        let answer = alert.press(key);
        self.answer_alert(answer, event_loop);
    }

    /// The pointer over the alert chooses the button under it.
    pub(super) fn hover_alert(&mut self, x: f64, y: f64) {
        let Some(index) = self.alert_button_at(x, y) else { return };
        if let Some(alert) = self.alert.as_mut().filter(|alert| alert.chosen != index) {
            alert.chosen = index;
            self.redraw();
        }
    }

    /// A click presses the button under it; elsewhere, it does nothing.
    pub(super) fn click_alert(&mut self, x: f64, y: f64, event_loop: &ActiveEventLoop) {
        let Some(index) = self.alert_button_at(x, y) else { return };
        let Some(alert) = &self.alert else { return };
        let answer = alert.click(index);
        self.answer_alert(answer, event_loop);
    }

    fn alert_button_at(&self, x: f64, y: f64) -> Option<usize> {
        self.alert_place()?.buttons.iter().position(|button| button.contains(x, y))
    }

    fn answer_alert(&mut self, answer: AlertAnswer, event_loop: &ActiveEventLoop) {
        if let AlertAnswer::Closes(action) = answer {
            self.alert = None;
            if let Some(command) = action {
                self.run(command, event_loop);
            }
            // Not allowed: the answer was another.
            if let Some(reply) = self.permission.take() {
                let _ = reply.send(false);
            }
        }
        self.redraw();
    }

    /// Takes their files from the loose workspaces at `places` and removes
    /// them, so that closing them leaves nothing.
    pub(super) fn discard_files_of(&mut self, places: &[WorkspacePlace]) {
        for &place in places {
            let Some(file) = self.change(|workbench, ports| workbench.forget_file(place, ports)) else { continue };
            if let Err(error) = FileKind::Workspace.path(&file).and_then(|path| {
                std::fs::remove_file(&path).map_err(|error| format!("cannot remove {}: {error}", path.display()))
            }) {
                eprintln!("telier: {error}");
            }
        }
    }
}

/// What to ask before losing what closing loses.
#[derive(Debug, PartialEq, Eq)]
struct Question {
    title: String,
    detail: String,
    /// The button that closes anyway.
    answer: &'static str,
}

/// What to ask before losing `lost`, each loss with the title of its pane,
/// for quitting telier if `quitting`.
fn question(lost: &[(String, Loss)], quitting: bool) -> Question {
    let programs: Vec<(&str, &str)> = lost
        .iter()
        .filter_map(|(title, loss)| match loss {
            Loss::Running { program, .. } => Some((program.as_str(), title.as_str())),
            Loss::Unsaved => None,
        })
        .collect();
    let unsaved: Vec<&str> =
        lost.iter().filter(|(_, loss)| *loss == Loss::Unsaved).map(|(title, _)| title.as_str()).collect();
    let title = match (unsaved.as_slice(), programs.as_slice()) {
        ([one], []) => format!("«{one}» has changes not saved"),
        (_, []) => format!("{} panes have changes not saved", unsaved.len()),
        ([], [(program, title)]) => format!("«{program}» is running in «{title}»"),
        ([], _) => {
            let names: Vec<&str> = programs.iter().map(|(program, _)| *program).collect();
            format!("{} programs are running: {}", names.len(), names.join(", "))
        }
        _ => "Changes not saved and programs running".to_string(),
    };
    let verb = if quitting { "Quitting" } else { "Closing" };
    let lost = match (unsaved.is_empty(), programs.len()) {
        (false, 0) => "loses the changes",
        (true, 1) => "ends it",
        (true, _) => "ends them",
        (false, _) => "loses the changes and ends the programs",
    };
    let answer = match (quitting, programs.is_empty()) {
        (true, _) => "Quit anyway",
        (false, true) => "Close without saving",
        (false, false) => "Close anyway",
    };
    Question { title, detail: format!("{verb} {lost}."), answer }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(program: &str, comes_back: bool) -> Loss {
        Loss::Running { program: program.into(), comes_back }
    }

    fn asked(title: &str, detail: &str, answer: &'static str) -> Question {
        Question { title: title.into(), detail: detail.into(), answer }
    }

    #[test]
    fn the_question_says_what_is_lost() {
        let notes = ("notes.md".to_string(), Loss::Unsaved);
        let build = ("Terminal".to_string(), running("cargo", false));
        let top = ("Monitor".to_string(), running("htop", true));
        assert_eq!(
            question(std::slice::from_ref(&notes), false),
            asked("«notes.md» has changes not saved", "Closing loses the changes.", "Close without saving")
        );
        assert_eq!(question(&[notes.clone(), notes.clone()], false).title, "2 panes have changes not saved");
        assert_eq!(
            question(std::slice::from_ref(&build), false),
            asked("«cargo» is running in «Terminal»", "Closing ends it.", "Close anyway")
        );
        assert_eq!(
            question(&[build.clone(), top], true),
            asked("2 programs are running: cargo, htop", "Quitting ends them.", "Quit anyway")
        );
        let both = question(&[notes, build], false);
        assert_eq!(
            (both.title.as_str(), both.detail.as_str()),
            ("Changes not saved and programs running", "Closing loses the changes and ends the programs.")
        );
    }
}
