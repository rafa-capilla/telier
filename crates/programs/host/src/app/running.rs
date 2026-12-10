//! Doing a [`Command`]: the workbench's through [`Workbench::apply`], and
//! then showing what changed; the host's and the window's here.
//!
//! [`Workbench::apply`]: workbench::open::Workbench::apply

use super::App;
use crate::commands::{Answers, Closing, Command, HostCommand, WindowCommand};
use crate::window_state::ThemeChoice;
use color_theme::Theme;
use winit::event_loop::ActiveEventLoop;
use workbench::commands::{Applied, Command as WorkbenchCommand, TabCommand};

impl App {
    /// Does `command`.
    pub(super) fn run(&mut self, command: impl Into<Command>, event_loop: &ActiveEventLoop) {
        match command.into() {
            Command::Workbench(command) => self.apply(command, event_loop),
            Command::Host(command) => self.run_host(command, event_loop),
            Command::Window(command) => self.run_window(command, event_loop),
        }
    }

    fn apply(&mut self, command: WorkbenchCommand, event_loop: &ActiveEventLoop) {
        self.close_answered(Closing::Workbench(command), Answers::default(), event_loop);
    }

    /// Does `closing`, first asking what it needs and was not answered:
    /// whether the loose workspaces without a name keep their files, and
    /// whether what the panes have may be lost.
    fn close_answered(&mut self, closing: Closing, answers: Answers, event_loop: &ActiveEventLoop) {
        let unnamed = match &closing {
            Closing::Workbench(command) => self.workbench.unnamed_closed_by(command),
            Closing::Quit => Vec::new(),
        };
        if let (Closing::Workbench(command), None, false) = (&closing, answers.discard_unnamed, unnamed.is_empty()) {
            self.ask_keep_or_discard(command.clone(), answers, &unnamed);
            return;
        }
        let lost = self.lost_by(&closing);
        if !answers.lose && !lost.is_empty() {
            self.ask_before_closing(closing, answers, &lost);
            return;
        }
        if answers.discard_unnamed == Some(true) {
            self.discard_files_of(&unnamed);
        }
        match closing {
            Closing::Workbench(command) => self.apply_anyway(command, event_loop),
            Closing::Quit => {
                self.cleanup();
                event_loop.exit();
            }
        }
    }

    /// Does `command`, even if it closes changes not written.
    fn apply_anyway(&mut self, command: WorkbenchCommand, event_loop: &ActiveEventLoop) {
        match &command {
            WorkbenchCommand::Tabs(TabCommand::ShowGroup(_) | TabCommand::ShowWorkspace(_)) => {
                self.finish_renaming(true)
            }
            // What has a file is saved as it is before it closes.
            WorkbenchCommand::Tabs(TabCommand::CloseGroup(_) | TabCommand::CloseWorkspace(_)) => {
                self.autosave.write_now(&self.workbench);
            }
            _ => {}
        }
        let room = self.chrome.layout_area();
        match self.change(|workbench, ports| workbench.apply(command, room, ports)) {
            Ok(Applied::Nothing) => {}
            Ok(Applied::Focus) => {
                self.send_focus();
                self.redraw();
            }
            Ok(Applied::Places) => {
                self.configure_all();
                self.redraw();
            }
            Ok(Applied::Shown) => self.refresh(),
            Ok(Applied::Tabs) => self.refresh_tabs(),
            Ok(Applied::Closed(after)) => self.after_closing(after, event_loop),
            Err(error) => {
                eprintln!("telier: {error}");
                self.refresh();
            }
        }
    }

    fn run_host(&mut self, command: HostCommand, event_loop: &ActiveEventLoop) {
        match command {
            HostCommand::Answered(closing, answers) => self.close_answered(closing, answers, event_loop),
            HostCommand::Permit => {
                if let Some(reply) = self.permission.take() {
                    let _ = reply.send(true);
                }
            }
            HostCommand::AnswerPanel(key, tag) => self.panels.send_to(key, &panel_protocol::ToPanel::Answered { tag }),
            HostCommand::Rename => {
                self.renaming = self.workbench.front_workspace().map(|workspace| workspace.name.clone());
                self.redraw();
            }
            HostCommand::Open(choice) => self.choose(choice),
            HostCommand::OpenWith(key, index) => self.open_with(key, index),
            HostCommand::OpenSettings => self.open_settings(),
            HostCommand::PickNewPane(hole) => self.pick_new_pane(hole),
            HostCommand::PressControl(key, index) => self.press_control(key, index),
        }
    }

    fn run_window(&mut self, command: WindowCommand, event_loop: &ActiveEventLoop) {
        match command {
            WindowCommand::SideBarWidth(width) => {
                let shown = self.chrome.side_bar_width(width) as f64 / self.chrome.scale;
                self.window_state.side = shown.round() as u32;
                self.configure_all();
                self.redraw();
            }
            WindowCommand::Theme(theme) => self.set_theme(theme),
            WindowCommand::SystemTheme => self.follow_system_theme(),
            WindowCommand::NextTheme => match self.window_state.theme_choice().next() {
                ThemeChoice::System => self.follow_system_theme(),
                ThemeChoice::Light => self.set_theme(Theme::Light),
                ThemeChoice::Dark => self.set_theme(Theme::Dark),
            },
            WindowCommand::ShowCells(shown) => {
                self.shows_cells = shown;
                self.redraw();
            }
            WindowCommand::Look(change) => self.change_look(change),
            WindowCommand::Tabs(place) => self.set_tabs(place),
            WindowCommand::Rounded(rounded) => self.set_rounded(rounded),
            WindowCommand::NewPanesAt(place) => self.set_new_panes_at(place),
            WindowCommand::Minimize => {
                if let Some(window) = &self.window {
                    window.set_minimized(true);
                }
            }
            WindowCommand::Maximize => {
                if let Some(window) = &self.window {
                    window.set_maximized(!window.is_maximized());
                }
            }
            WindowCommand::Quit => self.close_answered(Closing::Quit, Answers::default(), event_loop),
        }
    }
}
