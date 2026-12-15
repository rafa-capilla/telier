//! The tabs of the panel: a session each, all running, the one in front
//! shown under the tab bar (only there with more than one). Ctrl+Shift+T
//! opens a shell in a new one, Ctrl+Shift+W closes the one in front,
//! Ctrl+Tab and Ctrl+PageUp/PageDown go through them, and the pointer works
//! on their bar as in the web's. The pane closes with its last tab.

use crate::command::Program;
use crate::pty::{ShellOutput, Writer};
use crate::{resuming, TerminalPanel};
use panel_protocol::{Copied, ToHost};
use panel_toolkit::{Loss, MouseAction, MouseInput};
use program_resume::Resumer;
use terminal_core::session::{AfterExit, OnExit, Request, Session, TabKey};
use web_toolbar::tab_bar::{self, TabAction, TabBar, TabPart};

/// What the panel asks the host about to close a tab.
const CLOSE_TAB: &str = "close-tab";

/// A terminal of the panel.
pub struct Tab {
    pub session: Session,
    /// What its program writes.
    pub output: ShellOutput,
    /// The title while the program sets none: what runs.
    pub shown: String,
    /// Where its program reads, the same for each one launched in it.
    pub writer: Writer,
    /// The pointer shape its session asked for last.
    pub shape: &'static str,
    /// How what runs in it said it comes back, where the system lets know.
    pub resumer: Option<Resumer>,
}

impl Tab {
    /// Its title, or what runs.
    pub fn label(&self) -> String {
        self.session.title().unwrap_or_else(|| self.shown.clone())
    }

    /// The command running in its shell, which closing it ends; one that
    /// said how it comes back comes back when the pane opens again.
    pub fn loss(&self) -> Option<Loss> {
        let comes_back = self.resumer.as_ref().is_some_and(|resumer| resumer.resume().is_some());
        Some(Loss::Running { program: self.output.running()?, comes_back })
    }
}

/// Where the pointer was pressed: on the tabs (and which part) or on the
/// terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Tabs(Option<TabPart>),
    Terminal,
}

/// The tab a key asks for, among `count` with `front` in front.
fn action_of(key: TabKey, front: usize, count: usize) -> TabAction {
    match key {
        TabKey::New => TabAction::New,
        TabKey::Close => TabAction::Close(front),
        TabKey::Step { forward: true } => TabAction::Show((front + 1) % count.max(1)),
        TabKey::Step { forward: false } => TabAction::Show((front + count.max(1) - 1) % count.max(1)),
    }
}

impl TerminalPanel {
    /// Runs `action` on the session in front, and does what it asks.
    pub fn with_front(&mut self, action: impl FnOnce(&mut Session) -> bool) -> bool {
        let Some(tab) = self.tabs.get_mut(self.front) else { return false };
        let changed = action(&mut tab.session);
        let changed = self.follow_requests(self.front) || changed;
        self.follow_exits();
        changed
    }

    /// Does what the session of a tab asks: the host's part is sent with
    /// the next batch, the tabs' done here. Returns whether the tabs
    /// changed.
    pub fn follow_requests(&mut self, index: usize) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else { return false };
        let mut tab_keys = Vec::new();
        for request in tab.session.take_requests() {
            match request {
                Request::Copy { text, which } => {
                    self.to_host.push(ToHost::ClipboardSet { content: Copied::Text { text }, which })
                }
                Request::Paste(which) => self.to_host.push(ToHost::ClipboardGet { which, types: vec![] }),
                Request::Pointer(shape) => tab.shape = shape,
                Request::Tab(key) => tab_keys.push(key),
                Request::UnknownSequence(sequence) => {
                    if let Some(resumer) = tab.resumer.as_mut() {
                        resumer.sequence(&sequence);
                    }
                }
            }
        }
        for key in &tab_keys {
            self.choose(action_of(*key, self.front, self.tabs.len()));
        }
        !tab_keys.is_empty()
    }

    /// What the user chose: closing a tab where a command runs asks the
    /// host first, as closing the pane does.
    fn choose(&mut self, action: TabAction) {
        let TabAction::Close(index) = action else { return self.change(action) };
        let Some(tab) = self.tabs.get(index) else { return };
        let Some(loss) = tab.loss() else { return self.change(action) };
        self.asked_close = Some(index);
        self.to_host.push(ToHost::AskClosing { what: tab.label(), losses: vec![loss], tag: CLOSE_TAB.into() });
    }

    /// The user closes anyway the tab asked about.
    pub fn answered(&mut self, tag: &str) -> bool {
        match self.asked_close.take() {
            Some(index) if tag == CLOSE_TAB => {
                self.change(TabAction::Close(index));
                true
            }
            _ => false,
        }
    }

    /// Opens, shows or closes a tab.
    fn change(&mut self, action: TabAction) {
        match action {
            TabAction::New => match self.open_tab(&Program::Shell, OnExit::Ask, None) {
                Ok(tab) => {
                    self.tabs.insert(self.front + 1, tab);
                    self.show(self.front + 1);
                }
                Err(error) => eprintln!("telier-terminal: {error}"),
            },
            TabAction::Show(index) => self.show(index),
            TabAction::Close(index) if index < self.tabs.len() => {
                self.tabs.remove(index);
                if self.tabs.is_empty() {
                    self.closing = true;
                    return;
                }
                let front = if index < self.front { self.front - 1 } else { self.front };
                self.front = front.min(self.tabs.len() - 1);
                self.tabs[self.front].session.focus(self.focused);
                self.lay_out();
            }
            TabAction::Close(_) => {}
        }
    }

    /// Brings a tab to the front, with the focus the panel has.
    fn show(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if index != self.front {
            if let Some(tab) = self.tabs.get_mut(self.front) {
                tab.session.focus(false);
            }
            self.front = index;
            self.tabs[index].session.focus(self.focused);
        }
        self.lay_out();
    }

    /// Where the tab bar is, with the tabs there are now; what is left is
    /// each session's, which paints all of it again.
    pub fn lay_out(&mut self) {
        let (width, height, scale) = self.slot;
        self.tab_bar = TabBar::new(width, scale, self.tabs.len(), self.front);
        let height = height.saturating_sub(self.tab_bar.height().max(0) as u32).max(1);
        for tab in &mut self.tabs {
            tab.session.resize(width, height, scale);
        }
    }

    /// For each tab whose program has ended: closes it or launches the
    /// next one in it.
    pub fn follow_exits(&mut self) {
        let Some(waker) = self.waker.clone() else { return };
        let mut index = 0;
        while let Some(tab) = self.tabs.get_mut(index) {
            let program = match tab.session.take_after_exit() {
                None => {
                    index += 1;
                    continue;
                }
                Some(AfterExit::Close) => {
                    self.change(TabAction::Close(index));
                    continue;
                }
                Some(AfterExit::NewShell) => Program::Shell,
                Some(AfterExit::Run(line)) => Program::Line(line),
            };
            let (pty, output, resumer) = resuming::launch(waker.clone(), &program, &tab.writer, None);
            tab.shown = program.shown();
            tab.session.restart(Box::new(pty));
            tab.output = output;
            tab.resumer = resumer;
            index += 1;
        }
    }

    /// The pointer: on the tab bar, or on the terminal below it, where it
    /// stays from a press to its release.
    pub fn pointer(&mut self, mouse: &MouseInput) -> bool {
        let top = self.tab_bar.height();
        let on_tabs = match self.held {
            Some(held) => matches!(held, Held::Tabs(_)),
            None => mouse.y < f64::from(top),
        };
        let part = self.tab_bar.hit(mouse.x, mouse.y);
        let hovered = part.filter(|_| on_tabs);
        let changed = (hovered, on_tabs) != (self.hovered, self.over_tabs);
        (self.hovered, self.over_tabs) = (hovered, on_tabs);
        if on_tabs {
            let action = match (mouse.action, mouse.button) {
                (MouseAction::Press, Some(button)) => {
                    let (kept, action) = tab_bar::pressed(part, button);
                    self.held = Some(Held::Tabs(kept));
                    action
                }
                (MouseAction::Release, button) => {
                    let pressed = match self.held.take() {
                        Some(Held::Tabs(pressed)) => pressed,
                        _ => None,
                    };
                    tab_bar::released(pressed, part, button)
                }
                _ => None,
            };
            if let Some(action) = action {
                self.choose(action);
            }
            return true;
        }
        match mouse.action {
            MouseAction::Press => self.held = Some(Held::Terminal),
            MouseAction::Release => self.held = None,
            MouseAction::Move => {}
        }
        let below = MouseInput { y: mouse.y - f64::from(top), ..*mouse };
        self.with_front(|session| session.mouse(&below)) || changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_round_the_tabs() {
        let step = |forward: bool| TabKey::Step { forward };
        assert_eq!(action_of(step(true), 2, 3), TabAction::Show(0));
        assert_eq!(action_of(step(false), 0, 3), TabAction::Show(2));
        assert_eq!(action_of(step(true), 0, 1), TabAction::Show(0));
        assert_eq!(action_of(TabKey::Close, 1, 3), TabAction::Close(1));
        assert_eq!(action_of(TabKey::New, 1, 3), TabAction::New);
    }
}
