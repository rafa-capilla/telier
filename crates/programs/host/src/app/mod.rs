//! The host application: the window and what reaches it from the panels,
//! the CLI and OPCP. What is open, and how it changes, is the workbench's
//! ([`workbench::open::Workbench`]); this module drives it from the window
//! and the connections, through its ports: the panels' processes
//! ([`PanelRegistry`]) and the lock files ([`LockFileClaims`]).

mod asking;
mod carrying;
mod changes;
mod choices;
mod controls;
mod input_method;
mod keyboard;
mod menus;
mod operating;
mod painting;
mod pane_menu;
mod pane_states;
mod pointer;
mod reading;
mod requests;
mod running;
mod separate_windows;
mod window;
mod window_settings;

use crate::alert::Alert;
use crate::autosave::{AutoSave, NextSave};
use crate::clipboard::Clipboard;
use crate::commands::WindowCommand;
use crate::connections::{ConnectionId, ConnectionWriters, Connections};
use crate::input::bindings::Bindings;
use crate::input::shortcuts::ShortcutKeys;
use crate::input::Pointer;
use crate::kind_picker::KindPicker;
use crate::kinds::Kinds;
use crate::notice::Notice;
use crate::opcp::{Published, Request};
use crate::open_with::{Offers, Opener};
use crate::panel_processes::PanelRegistry;
use crate::placement::separate_window::{SeparateWindow, SharedWindow};
use crate::project_folders::{FolderFound, ProjectFolders};
use crate::window_chrome::{ChromeHit, ShownPane, WindowChrome};
use crate::window_claims::LockFileClaims;
use crate::window_state::WindowState;
use crate::workshop_falls::WorkshopFalls;
use color_theme::{Palette, Theme, ThemeColors};
use menus::HostMenu;
use panel_protocol::{Incoming, TextArea, ToHost, ToPanel};
use settings::{Config, Decorations};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{KeyCode, ModifiersState};
use winit::window::WindowId;
use workbench::open::{PaneKey, Workbench};
use workbench::ports::WorkbenchPorts;
use workbench::saved::{LooseWorkspace, Project};
use workbench::start_folders::StartFolders;
use workbench::tiling::Bounds;

/// What other threads hand to the window loop.
pub enum UserEvent {
    /// A message from a connection (a panel or the CLI).
    Message(ConnectionId, Incoming<ToHost>),
    Disconnected(ConnectionId),
    Opcp(Request),
    /// The programs to open the file of a pane with.
    OpenWith(Offers),
    /// The project of a folder that a panel asked to open.
    Folder(FolderFound),
    /// What the desktop asks for, dark or light, as its portal says.
    SystemAppearance(system_appearance::Preference),
    /// A signal asks the host to exit.
    Quit,
}

/// What the window opens with.
pub enum Start {
    /// What was open last time; with nothing, the workshop, to choose.
    Last,
    /// A pane alone, in a loose workspace: a terminal with `-n`.
    Pane {
        kind: String,
        arguments: Vec<String>,
        name: Option<String>,
    },
    Project(Project),
    /// A workspace, and the name of its file if it is a loose one.
    Workspace(LooseWorkspace, Option<String>),
}

/// How often to look for panels that ended before saying hello.
const HELLO_LOOK: Duration = Duration::from_millis(200);

pub struct App {
    workbench: Workbench,
    panels: PanelRegistry,
    claims: LockFileClaims,
    autosave: AutoSave,
    window: Option<SharedWindow>,
    surface: Option<softbuffer::Surface<SharedWindow, SharedWindow>>,
    /// Size, maximized, theme and where the tabs go, to remember on exit.
    window_state: WindowState,
    /// Where the window's parts are, as last laid out.
    chrome: WindowChrome,
    /// What each gesture and key does where it happens, in every window.
    bindings: Bindings,
    /// The keys chosen for the shortcuts, which make the table's.
    shortcut_keys: ShortcutKeys,
    /// The pane that records a shortcut: while it has the keys, it gets
    /// them all.
    grabbing_keys: Option<PaneKey>,
    /// What the pointer is doing over the main window.
    pointer: Pointer,
    /// The new name of the workspace in front, while it is being typed.
    renaming: Option<String>,
    /// What the window is telling the user.
    notice: Option<Notice>,
    menu: Option<HostMenu>,
    /// A question over everything, which takes the pointer and the keys.
    alert: Option<Alert>,
    /// Where the answer goes while the alert asks whether a program may do
    /// an OPCP operation.
    permission: Option<tokio::sync::oneshot::Sender<bool>>,
    /// While the keys move among the panes, the pane that had them.
    navigation: Option<PaneKey>,
    /// While navigating, the hole chosen instead of a pane, if one is.
    chosen_hole: Option<Bounds>,
    /// The part around the panes with the focus, given by the keys: it
    /// gets them instead of a pane.
    focused_part: Option<ChromeHit>,
    /// The cells shown over the window, from the program's menu, to line
    /// things up with them; not kept.
    shows_cells: bool,
    /// While navigating, the picker of a new pane, if open.
    kind_picker: Option<KindPicker>,
    /// The key that did something, whose repeats go nowhere while held.
    held_key: Option<KeyCode>,
    modifiers: ModifiersState,
    socket_path: PathBuf,
    opcp: Option<Published>,
    /// The font of the bars, loaded with the window.
    bar_font: Option<Box<dyn pixel_canvas::Typeface>>,
    /// The palettes of the dark and the light theme, with the user's colours.
    palettes: [Palette; 2],
    /// The colours of the configuration, which go over those of the style.
    user_colors: ThemeColors,
    /// The clipboards, opened with the window.
    clipboard: Option<Box<dyn Clipboard>>,
    clipboard_backend: Option<String>,
    /// The panes in separate windows, and the one of them with the
    /// keyboard, if any.
    separate_windows: Vec<SeparateWindow>,
    focused_separate_window: Option<PaneKey>,
    opener: Opener,
    project_folders: ProjectFolders,
    /// The pane each CLI connection runs in, as it said.
    callers: std::collections::HashMap<ConnectionId, PaneKey>,
    /// The connections that want the window's settings when they change.
    settings_watchers: Vec<ConnectionId>,
    /// The theme the desktop asks for, once it has said.
    system_theme: Option<Theme>,
    /// The programs to open the file of a pane with, as last found.
    offers: Option<Offers>,
    /// The identifiers made here for what panes have open.
    made_states: std::collections::HashSet<String>,
    /// Where the panes that write text do it.
    text_areas: std::collections::HashMap<PaneKey, TextArea>,
    /// Everything is saved and stopping: a panel that ends is not a pane
    /// that closes.
    ending: bool,
    workshop_falls: WorkshopFalls,
    /// Why the host ends, if it is not well.
    pub failure: Option<String>,
}

impl App {
    pub fn new(
        writers: ConnectionWriters,
        socket_path: PathBuf,
        runtime_folder: PathBuf,
        kinds: Kinds,
        opcp: Option<Published>,
        (opener, project_folders): (Opener, ProjectFolders),
        config: &Config,
    ) -> Self {
        let mut environment: Vec<(String, OsString)> =
            vec![("TELIER_SOCKET".to_string(), socket_path.clone().into_os_string())];
        if let Some((name, value)) = opcp.as_ref().map(Published::parent_variable) {
            environment.push((name.to_string(), value.into_os_string()));
        }
        let offered_kinds = kinds.offered();
        let panels = PanelRegistry::new(Connections::new(writers), kinds, runtime_folder, environment);
        let colors = &config.theme;
        let window_state = WindowState::load();
        let shortcut_keys = crate::shortcut_file::load();
        let mut workbench = Workbench::new();
        workbench.set_start_folders(StartFolders {
            home: Some(workbench_files::expand("~")),
            launch: std::env::current_dir().ok(),
        });
        Self {
            workbench,
            panels,
            claims: LockFileClaims::new(socket_path.clone()),
            autosave: AutoSave::new(),
            window: None,
            surface: None,
            window_state,
            chrome: WindowChrome::new(config.window.decorations == Decorations::Telier, offered_kinds),
            bindings: Bindings::with_keys(&shortcut_keys),
            shortcut_keys,
            grabbing_keys: None,
            pointer: Pointer::default(),
            renaming: None,
            notice: None,
            menu: None,
            alert: None,
            permission: None,
            navigation: None,
            chosen_hole: None,
            focused_part: None,
            shows_cells: false,
            kind_picker: None,
            held_key: None,
            modifiers: ModifiersState::empty(),
            socket_path,
            opcp,
            bar_font: None,
            palettes: window_settings::palettes(&window_state, colors),
            user_colors: colors.clone(),
            clipboard: None,
            clipboard_backend: config.clipboard.backend.clone(),
            separate_windows: Vec::new(),
            focused_separate_window: None,
            opener,
            project_folders,
            callers: Default::default(),
            settings_watchers: Vec::new(),
            system_theme: None,
            offers: None,
            made_states: Default::default(),
            text_areas: std::collections::HashMap::new(),
            ending: false,
            workshop_falls: WorkshopFalls::default(),
            failure: None,
        }
    }

    /// Runs `change` on the workbench, with the panels and the claims as
    /// its ports.
    fn change<Output>(&mut self, change: impl FnOnce(&mut Workbench, &mut WorkbenchPorts<'_>) -> Output) -> Output {
        let mut ports = WorkbenchPorts { panels: &mut self.panels, claims: &mut self.claims };
        change(&mut self.workbench, &mut ports)
    }

    // --- Look ---

    fn palette(&self) -> &Palette {
        match self.window_state.theme {
            Theme::Dark => &self.palettes[0],
            Theme::Light => &self.palettes[1],
        }
    }

    // --- What is shown ---

    /// Lays out the window's own parts.
    fn lay_out_chrome(&mut self) {
        self.count_controls();
        self.chrome.lay_out(&self.workbench, &self.window_state);
        self.place_bar_ends();
    }

    /// Lays out what is shown (the workshop, or the workspace in front),
    /// grows the buffers and tells each pane shown its slot.
    fn configure_all(&mut self) {
        self.lay_out_chrome();
        // Each buffer fits the largest window.
        let bytes = std::iter::once(self.chrome.size)
            .chain(self.separate_windows.iter().map(|separate| separate.size))
            .map(|(width, height)| width as u64 * height as u64 * 4)
            .max()
            .unwrap_or_default()
            .max(4);
        for (key, process) in self.panels.iter_mut() {
            if let Err(error) = process.ensure_buffer(bytes) {
                eprintln!("telier: cannot make the buffer of pane {key}: {error}");
            }
        }
        for pane in &self.chrome.panes {
            self.configure_pane(pane);
        }
        for pane in self.separate_windows.iter().map(|separate| separate.slot()).collect::<Vec<_>>() {
            self.configure_pane(&pane);
        }
        self.update_title();
    }

    fn configure_pane(&self, pane: &ShownPane) {
        let Some(process) = self.panels.get(pane.key) else { return };
        let (width, height) = (pane.rect.width, pane.rect.height.saturating_sub(pane.bar_height));
        let (Some(connection), true) = (process.connection, height > 0 && width > 0) else { return };
        let buffer = process.buffer_path().to_string_lossy().into_owned();
        let scale = self.separate_window(pane.key).map_or(self.chrome.scale, |separate| separate.scale);
        let (theme, palette) = (self.window_state.theme, Some(*self.palette()));
        let configure = ToPanel::Configure { width, height, scale, buffer, theme, palette };
        self.panels.connections.send(connection, &configure);
    }

    fn update_title(&self) {
        let Some(window) = &self.window else { return };
        let title = match (self.workbench.workshop(), self.workbench.front_group()) {
            (None, Some(group)) => match group.front_workspace() {
                Some(workspace) => format!("{} · {}", group.label(), workspace.name),
                None => group.label().to_string(),
            },
            _ => "telier".to_string(),
        };
        window.set_title(&title);
    }

    /// Tells each panel whether it has the focus: the one of the own
    /// window with the keyboard, or the one with it in the window; none of
    /// these while the keys move among the panes.
    fn send_focus(&mut self) {
        let focused = self.focused_separate_window.or(self.pane_with_the_keys());
        if let Some(process) = focused.and_then(|key| self.panels.get_mut(key)) {
            process.focused_at = Some(std::time::Instant::now());
        }
        for (key, _) in self.workbench.panes() {
            self.panels.send_to(key, &ToPanel::Focus { focused: Some(key) == focused });
        }
        self.offer_input_method();
    }

    fn refresh(&mut self) {
        // What is shown may have changed under the navigation.
        self.navigation = self.navigation.filter(|_| self.workbench.navigable_pane().is_some());
        self.kind_picker = self.kind_picker.take().filter(|_| self.navigation.is_some());
        let tiling = self.workbench.front_workspace().map(|workspace| &workspace.tiling);
        self.chosen_hole =
            self.chosen_hole.filter(|_| self.navigation.is_some()).and_then(|hole| tiling?.hole_at(hole));
        self.configure_all();
        // A part with the focus keeps it if it is still there.
        self.focused_part = self.focused_part.filter(|&part| self.chrome.focusable_rect(part).is_some());
        self.send_focus();
        self.redraw();
    }

    fn refresh_tabs(&mut self) {
        self.lay_out_chrome();
        self.update_title();
        self.redraw();
    }

    fn redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        for separate in &self.separate_windows {
            separate.window.request_redraw();
        }
    }

    /// Saves, stops every pane and removes the sockets and buffers.
    pub fn cleanup(&mut self) {
        if std::mem::replace(&mut self.ending, true) {
            return;
        }
        if self.window.is_some() {
            self.window_state.save();
        }
        self.autosave.write_now(&self.workbench);
        self.remove_states_left();
        self.panels.stop_all();
        local_sockets::release(&self.socket_path);
        // Removes the OPCP sockets.
        self.opcp = None;
    }

    /// Lets go of all that uses the connection of the event loop.
    fn release_windows(&mut self) {
        self.clipboard = None;
        self.separate_windows.clear();
        self.surface = None;
        self.window = None;
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        if let Err(error) = self.create_window(event_loop) {
            eprintln!("telier: {error}");
            self.cleanup();
            event_loop.exit();
            return;
        }
        self.configure_all();
    }

    /// The event loop closes its connection when it ends: what uses it goes
    /// before.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.cleanup();
        self.release_windows();
        self.panels.connections.flush();
    }

    /// Saves what changed, wherever the change came from: after each batch
    /// of events.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.ending {
            return;
        }
        self.sync_separate_windows(event_loop);
        self.remove_dropped_states();
        for key in self.panels.ended_before_hello() {
            let name = self.workbench.pane(key).map_or_else(String::new, |pane| pane.name.clone());
            eprintln!("telier: pane '{name}' ended before it started");
            self.panel_ended(key, event_loop);
        }
        // A panel that has not said hello may end without a word: look again soon.
        let next_look = self.panels.awaiting_hello().then(|| Instant::now() + HELLO_LOOK);
        let next_save = match self.autosave.write_when_due(&self.workbench) {
            NextSave::Nothing => None,
            NextSave::WriteAt(due) => Some(due),
        };
        if self.pointer.settle_drop(Instant::now()) {
            self.redraw();
        }
        if self.notice.as_ref().is_some_and(|notice| notice.is_over(Instant::now())) {
            self.notice = None;
            self.redraw();
        }
        let notice_over = self.notice.as_ref().map(Notice::until);
        match next_look.into_iter().chain(next_save).chain(notice_over).chain(self.pointer.drop_rest_due()).min() {
            Some(due) => event_loop.set_control_flow(ControlFlow::WaitUntil(due)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        if self.ending {
            return;
        }
        match event {
            UserEvent::Message(connection, message) => self.handle_message(connection, message, event_loop),
            UserEvent::Opcp(request) => self.handle_opcp(request, event_loop),
            UserEvent::Folder(found) => self.folder_found(found),
            UserEvent::OpenWith(offers) => self.offers_found(offers),
            UserEvent::SystemAppearance(preference) => {
                self.system_theme_is(window_settings::theme_of_preference(preference))
            }
            UserEvent::Quit => {
                self.cleanup();
                event_loop.exit();
            }
            UserEvent::Disconnected(connection) => {
                // A pane that disconnects closes its slot; the CLI has no slot.
                match self.panels.key_of_connection(connection) {
                    Some(key) => self.panel_ended(key, event_loop),
                    None => self.panels.connections.forget(connection),
                }
                self.settings_watchers.retain(|&watcher| watcher != connection);
                self.callers.remove(&connection);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        if let Some(separate) = self.separate_windows.iter().position(|separate| separate.window.id() == window) {
            return self.separate_window_event(separate, event, event_loop);
        }
        match event {
            WindowEvent::CloseRequested => self.run(WindowCommand::Quit, event_loop),
            WindowEvent::RedrawRequested => self.paint(),
            // Windows makes a minimized window of no size: it keeps the one it had.
            WindowEvent::Resized(size) if size.width == 0 || size.height == 0 => {}
            WindowEvent::Resized(size) => self.resized(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.chrome.scale = scale_factor;
                self.configure_all();
            }
            WindowEvent::ThemeChanged(theme) => self.system_theme_is(window_settings::theme_of(theme)),
            WindowEvent::CursorMoved { position, .. } => self.pointer_moved(None, position.x, position.y, event_loop),
            WindowEvent::CursorLeft { .. } => self.pointer_left(None),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::MouseInput { state, button, .. } => self.button_changed(None, state, button, event_loop),
            WindowEvent::MouseWheel { delta, .. } => self.wheel_turned(None, delta, event_loop),
            // Already down when the window got the focus: it was not pressed
            // here.
            WindowEvent::KeyboardInput { is_synthetic: true, event, .. } if event.state.is_pressed() => {}
            WindowEvent::KeyboardInput { event, .. } => self.key_event(&event, event_loop),
            WindowEvent::Ime(event) => {
                // Renaming has no input method, nor has moving among panes.
                if let Some(key) = self.pane_with_the_keys().filter(|_| self.renaming.is_none()) {
                    self.input_method_event(event, key);
                }
            }
            _ => {}
        }
    }
}
