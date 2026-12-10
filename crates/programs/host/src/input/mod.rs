//! The window's input, with no window: what the pointer does where it is
//! ([`zones`]), the gesture that makes (a press, a click, a double click,
//! a drag), and what that does there, as the table of [`bindings`] says.
//! It gives back [`Effect`]s for the host to carry out: commands, input
//! for a panel, the pointer's shape, the window's own moves.

pub mod bindings;
pub mod carrying;
mod dragging;
mod hovering;
mod pressing;
pub mod shortcuts;
#[cfg(test)]
mod tests;
pub mod zones;

use crate::commands::{Command, HostCommand, WindowCommand};
use crate::window_chrome::WindowChrome;
use crate::window_layout::{BarPlace, WindowBorder};
use bindings::{Bindings, Modifiers};
pub use dragging::{Drag, DropRest};
pub use hovering::Lit;
use panel_protocol::{MouseAction, MouseButton, MouseInput, ScrollInput};
use std::time::{Duration, Instant};
use winit::window::CursorIcon;
use workbench::commands::{PaneCommand, TabCommand, TilingCommand};
use workbench::open::{PaneKey, WorkspacePlace};
use zones::Zone;

/// Two presses on the same zone within this time make a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What the input needs to know of the window, as it is now.
pub struct Scene<'a> {
    /// What each gesture does where it happens.
    pub bindings: &'a Bindings,
    pub chrome: &'a WindowChrome,
    /// The group and the workspace in front, unless the workshop is or
    /// the window is a separate one.
    pub front: Option<WorkspacePlace>,
    /// The pane with the focus in the window.
    pub focused: Option<PaneKey>,
    /// The side of the window under the pointer, if it resizes it there.
    pub border: Option<WindowBorder>,
    pub tabs: BarPlace,
    pub modifiers: Modifiers,
    /// The shape a panel asked for the pointer over it.
    pub panel_cursor: &'a dyn Fn(PaneKey) -> Option<CursorIcon>,
}

/// A button that opens a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuButton {
    Program,
    Projects,
    /// The ≡ of a pane's bar.
    Pane(PaneKey),
}

/// What the host has to do for the input.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Run(Command),
    /// The pointer for a panel, in its pane.
    Mouse(PaneKey, MouseInput),
    Scroll(PaneKey, ScrollInput),
    /// What a panel dragged was let go: there, or nowhere.
    ContentDropped {
        from: PaneKey,
        drag: u64,
        landing: Option<carrying::Landing>,
    },
    Cursor(CursorIcon),
    Redraw,
    /// Lay out and show all again.
    Refresh,
    /// The compositor moves the window, or resizes it from a side.
    MoveWindow,
    ResizeWindow(WindowBorder),
    /// The desktop's menu for the window, at this point.
    WindowMenu(f64, f64),
    OpenMenu(MenuButton),
    SaveWindowState,
}

/// Each kind of command is an effect that runs it.
macro_rules! run_effect {
    ($($asked:ty),*) => {$(
        impl From<$asked> for Effect {
            fn from(command: $asked) -> Self {
                Effect::Run(command.into())
            }
        }
    )*};
}

run_effect!(Command, PaneCommand, TilingCommand, TabCommand, HostCommand, WindowCommand);

/// A button pressed on a zone, and what dragging from there would do.
#[derive(Clone, Debug)]
struct Press {
    button: MouseButton,
    zone: Zone,
    from: (f64, f64),
    /// The workspace in front when pressed.
    front: Option<WorkspacePlace>,
    drag: Option<bindings::Action>,
}

/// What the pointer is doing over a window.
#[derive(Default)]
pub struct Pointer {
    /// In pixels of the window.
    pub position: (f64, f64),
    press: Option<Press>,
    /// The last press, for double clicks.
    last_press: Option<(Zone, Instant)>,
    pub drag: Option<Drag>,
    drag_button: Option<MouseButton>,
    /// The pane that got a button press on its content, with that button:
    /// it gets the pointer until the button goes up, also outside it.
    pub captured: Option<(PaneKey, MouseButton)>,
    /// What the panel that has the pointer drags from its content.
    pub carried: Option<carrying::Carried>,
    /// What is under the pointer, lit.
    pub hovered: Lit,
    /// While dragging a pane, where it would go and since when, and whether
    /// it has been held there long enough to show how all would end.
    pub drop_rest: Option<DropRest>,
    /// Wheel movement not yet sent, in lines.
    wheel_lines: f64,
}

impl Pointer {
    /// The pointer left the window: nothing is hovered. True if something
    /// was.
    pub fn leave_window(&mut self) -> bool {
        std::mem::take(&mut self.hovered) != Lit::default()
    }

    /// What is open changed under a drag: it stops, unless it is a tab's.
    pub fn forget_drag(&mut self) {
        if self.carried.take().is_some() {
            self.drop_rest = None;
        }
        if !matches!(self.drag, Some(Drag::Tab { .. })) {
            self.drag = None;
            self.drop_rest = None;
        }
    }

    /// Adds wheel movement; the whole lines of it there are now.
    pub fn turn_wheel(&mut self, lines: f64) -> i32 {
        self.wheel_lines += lines;
        let whole = self.wheel_lines.trunc();
        self.wheel_lines -= whole;
        whole as i32
    }

    /// The wheel, for the pane under the pointer.
    pub fn scroll(&self, wheel: ScrollInput, chrome: &WindowChrome) -> Vec<Effect> {
        let (x, y) = self.position;
        let pane = chrome.pane_at(x, y).filter(|_| !chrome.outside_dialog(x, y));
        pane.map(|pane| Effect::Scroll(pane.key, wheel)).into_iter().collect()
    }

    /// The pointer for the pane under it, or for the one that has it
    /// captured.
    fn for_panel(&self, scene: &Scene, action: MouseAction, button: Option<MouseButton>) -> Option<Effect> {
        let (x, y) = self.position;
        let (key, pane_x, pane_y) = match self.captured {
            Some((key, _)) => {
                let pane = scene.chrome.pane(key)?;
                (key, x - pane.rect.x as f64, y - pane.content_top())
            }
            None if scene.chrome.outside_dialog(x, y) => return None,
            None => scene.chrome.pane_point(x, y)?,
        };
        let modifiers = scene.modifiers;
        let input = MouseInput {
            x: pane_x,
            y: pane_y,
            action,
            button: button.or(self.captured.map(|(_, button)| button)),
            shift: modifiers.shift,
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
        };
        Some(Effect::Mouse(key, input))
    }
}
