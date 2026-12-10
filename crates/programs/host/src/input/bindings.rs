//! What each gesture does where it happens: a table of bindings, each a
//! context, a trigger and the modifiers held, to an action.
//! The defaults are here; the configuration, and settings shown later,
//! only change the table.

use panel_protocol::MouseButton;
use winit::keyboard::KeyCode;
use workbench::geometry::Edge;

/// Where a gesture happens. A zone is in several, from the most general
/// to its own ([`super::zones::Zone::contexts`]); the most concrete with a
/// binding for the gesture wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Window,
    WindowBorder,
    TitleBar,
    MinimizeButton,
    MaximizeButton,
    CloseButton,
    ProgramMenuButton,
    ThemeButton,
    SettingsButton,
    Tabs,
    ProjectTab,
    WorkspaceTab,
    TabClose,
    ProjectPlus,
    WorkspacePlus,
    NewPane,
    SideBarEdge,
    /// The panes of the workspace in front, and what is between them.
    Workspace,
    Divider,
    Hole,
    HoleSide,
    Pane,
    PaneBar,
    /// The bar of a pane in a separate window, which is also its title bar.
    SeparateBar,
    PaneMenuButton,
    PaneCloseButton,
    /// A button of a pane's bar for what the pane shows.
    PaneControl,
    /// The pushpin of a pane's bar.
    PanePin,
    FloatGrip,
    /// What a panel shows: what no binding takes goes to the panel.
    PaneContent,
    /// No pane has the keys: they move among the panes.
    Navigation,
}

/// What the pointer does: a press, a press and release on the same zone,
/// a second press soon after the first, or moving with the button down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Press(MouseButton),
    Click(MouseButton),
    DoubleClick(MouseButton),
    Drag(MouseButton),
    /// A key, by its place, with exactly the modifiers of its binding.
    Key(KeyCode),
}

/// The modifier keys held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { shift: false, ctrl: false, alt: false };
    pub const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ctrl: true, alt: false };
    pub const SHIFT: Modifiers = Modifiers { shift: true, ctrl: false, alt: false };
    pub const CTRL: Modifiers = Modifiers { shift: false, ctrl: true, alt: false };
    pub const CTRL_ALT: Modifiers = Modifiers { shift: false, ctrl: true, alt: true };

    /// Whether all of `other` are held in these.
    fn holds(self, other: Modifiers) -> bool {
        (self.shift || !other.shift) && (self.ctrl || !other.ctrl) && (self.alt || !other.alt)
    }

    fn count(self) -> usize {
        [self.shift, self.ctrl, self.alt].into_iter().filter(|&held| held).count()
    }
}

/// Something the user can ask for; what it is about comes
/// from the zone where it is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    MinimizeWindow,
    MaximizeWindow,
    Quit,
    MoveWindow,
    ResizeWindow,
    WindowMenu,
    ProgramMenu,
    /// Goes to the next of the desktop's theme, the light one and the dark
    /// one, round.
    NextTheme,
    ProjectsMenu,
    ShowTab,
    /// Renames the workspace whose tab was in front.
    RenameTab,
    CloseTab,
    ReorderTabs,
    NewWorkspace,
    FocusPane,
    ClosePane,
    PaneMenu,
    /// Tells the panel that a control of its bar was pressed.
    PressControl,
    /// Pins the pane at its size, or unpins it.
    TogglePin,
    /// A pane by its bar: to another place, or a floating one, anywhere.
    MovePane,
    ResizeFloating,
    /// A new pane at the right of the one with the focus.
    NewPane,
    /// A new pane after all the others.
    NewPaneAfterAll,
    /// A new pane where it is dropped.
    PlaceNewPane,
    MoveDivider,
    /// Only the piece of the divider under the pointer.
    MoveDividerPiece,
    EqualizeDivider,
    /// Chooses the hole and opens the picker of a new pane for it.
    PickInHole,
    FillHole,
    ResizeSideBar,
    /// Takes the keys from the pane with the focus, to move among the panes.
    Navigate,
    /// Goes to the pane or hole at that side of the chosen one.
    FocusTowards(Edge),
    /// The panes at the side of the hole there, from the chosen pane, fill it.
    FillHoleTowards(Edge),
    /// Moves the divider at that side of the chosen pane, as if dragged.
    MoveDividerTowards(Edge),
    /// The same, only its piece of the line.
    MoveDividerPieceTowards(Edge),
    /// Opens the picker of a new pane, beside the chosen one or in the
    /// chosen hole.
    PickNewPane,
    /// Brings the settings to the front, or opens them.
    OpenSettings,
    /// Gives the keys to the pane moved to; on a hole, opens the picker of
    /// a new pane for it.
    EnterPane,
    /// Gives the key, and the keys, to the pane that had them.
    PassKey,
}

/// In `context`, `trigger` with `modifiers` held does `action`; with no
/// action, nothing, and the contexts around it are not asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub context: Context,
    pub trigger: Trigger,
    pub modifiers: Modifiers,
    pub action: Option<Action>,
}

/// The bindings in use.
#[derive(Clone, Debug)]
pub struct Bindings(pub Vec<Binding>);

impl Default for Bindings {
    fn default() -> Self {
        use Action::*;
        use MouseButton::{Left, Middle, Right};
        use Trigger::*;
        let plain = |context, trigger, action| Binding { context, trigger, modifiers: Modifiers::NONE, action };
        let with_ctrl_shift =
            |context, trigger, action| Binding { context, trigger, modifiers: Modifiers::CTRL_SHIFT, action };
        let mut bindings = vec![
            plain(Context::WindowBorder, Press(Left), Some(ResizeWindow)),
            plain(Context::MinimizeButton, Press(Left), Some(MinimizeWindow)),
            plain(Context::MaximizeButton, Press(Left), Some(MaximizeWindow)),
            plain(Context::CloseButton, Press(Left), Some(Quit)),
            plain(Context::TitleBar, DoubleClick(Left), Some(MaximizeWindow)),
            plain(Context::TitleBar, Press(Left), Some(MoveWindow)),
            plain(Context::TitleBar, Press(Right), Some(WindowMenu)),
            plain(Context::ProgramMenuButton, Click(Left), Some(ProgramMenu)),
            plain(Context::ThemeButton, Click(Left), Some(NextTheme)),
            plain(Context::SettingsButton, Click(Left), Some(OpenSettings)),
            plain(Context::ProjectTab, Press(Left), Some(ShowTab)),
            plain(Context::ProjectTab, Drag(Left), Some(ReorderTabs)),
            plain(Context::WorkspaceTab, Press(Left), Some(ShowTab)),
            plain(Context::WorkspaceTab, Click(Left), Some(RenameTab)),
            plain(Context::WorkspaceTab, Drag(Left), Some(ReorderTabs)),
            plain(Context::TabClose, Press(Left), Some(CloseTab)),
            plain(Context::ProjectPlus, Click(Left), Some(ProjectsMenu)),
            plain(Context::WorkspacePlus, Press(Left), Some(NewWorkspace)),
            plain(Context::NewPane, Click(Left), Some(NewPane)),
            plain(Context::NewPane, Drag(Left), Some(PlaceNewPane)),
            plain(Context::SideBarEdge, Drag(Left), Some(ResizeSideBar)),
            plain(Context::Divider, DoubleClick(Left), Some(EqualizeDivider)),
            plain(Context::Divider, Drag(Left), Some(MoveDivider)),
            Binding {
                context: Context::Divider,
                trigger: Drag(Left),
                modifiers: Modifiers::SHIFT,
                action: Some(MoveDividerPiece),
            },
            plain(Context::Hole, Click(Left), Some(PickInHole)),
            plain(Context::HoleSide, Press(Left), Some(FillHole)),
            plain(Context::PaneBar, Press(Left), Some(FocusPane)),
            plain(Context::PaneBar, Drag(Left), Some(MovePane)),
            plain(Context::PaneBar, Press(Middle), Some(ClosePane)),
            plain(Context::SeparateBar, Press(Left), Some(MoveWindow)),
            plain(Context::SeparateBar, Drag(Left), None),
            plain(Context::SeparateBar, Press(Right), Some(WindowMenu)),
            plain(Context::PaneCloseButton, Press(Left), Some(ClosePane)),
            plain(Context::PaneCloseButton, Drag(Left), None),
            plain(Context::PaneControl, Press(Left), None),
            plain(Context::PaneControl, Click(Left), Some(PressControl)),
            plain(Context::PaneControl, Drag(Left), None),
            plain(Context::PanePin, Press(Left), None),
            plain(Context::PanePin, Click(Left), Some(TogglePin)),
            plain(Context::PanePin, Drag(Left), None),
            plain(Context::PaneMenuButton, Press(Left), None),
            plain(Context::PaneMenuButton, Click(Left), Some(PaneMenu)),
            plain(Context::PaneMenuButton, Drag(Left), None),
            plain(Context::FloatGrip, Press(Left), Some(FocusPane)),
            plain(Context::FloatGrip, Drag(Left), Some(ResizeFloating)),
            with_ctrl_shift(Context::Window, Key(KeyCode::Backspace), Some(Navigate)),
            with_ctrl_shift(Context::Navigation, Key(KeyCode::Backspace), Some(PassKey)),
            plain(Context::Navigation, Key(KeyCode::Delete), Some(ClosePane)),
            plain(Context::Navigation, Key(KeyCode::Enter), Some(EnterPane)),
            with_ctrl_shift(Context::Navigation, Key(KeyCode::KeyN), Some(PickNewPane)),
            with_ctrl_shift(Context::Navigation, Key(KeyCode::Comma), Some(OpenSettings)),
            // On a part around the panes with the focus.
            plain(Context::Tabs, Key(KeyCode::Enter), Some(ShowTab)),
            plain(Context::Tabs, Key(KeyCode::Delete), Some(CloseTab)),
            plain(Context::ProjectPlus, Key(KeyCode::Enter), Some(ProjectsMenu)),
            plain(Context::WorkspacePlus, Key(KeyCode::Enter), Some(NewWorkspace)),
            plain(Context::NewPane, Key(KeyCode::Enter), Some(NewPaneAfterAll)),
        ];
        let directions = [
            (KeyCode::KeyW, KeyCode::ArrowUp, Edge::Top),
            (KeyCode::KeyA, KeyCode::ArrowLeft, Edge::Left),
            (KeyCode::KeyS, KeyCode::ArrowDown, Edge::Bottom),
            (KeyCode::KeyD, KeyCode::ArrowRight, Edge::Right),
        ];
        for (letter, arrow, edge) in directions {
            for code in [letter, arrow] {
                let key =
                    |modifiers, action| Binding { context: Context::Navigation, trigger: Key(code), modifiers, action };
                bindings.push(key(Modifiers::NONE, Some(FocusTowards(edge))));
                bindings.push(key(Modifiers::SHIFT, Some(FillHoleTowards(edge))));
                bindings.push(key(Modifiers::CTRL_SHIFT, Some(MoveDividerTowards(edge))));
                bindings.push(key(Modifiers::CTRL, Some(MoveDividerPieceTowards(edge))));
            }
            // From the pane with the keys too, without navigating first.
            bindings.push(Binding {
                context: Context::Window,
                trigger: Key(arrow),
                modifiers: Modifiers::CTRL_ALT,
                action: Some(FocusTowards(edge)),
            });
        }
        Bindings(bindings)
    }
}

impl Bindings {
    /// The action of `trigger` with `modifiers` held, in the most concrete
    /// of `contexts` (from the most general to the most concrete) that
    /// binds it; of those that fit there, the one with most modifiers.
    pub fn find(&self, contexts: &[Context], trigger: Trigger, modifiers: Modifiers) -> Option<Action> {
        contexts.iter().rev().find_map(|&context| {
            self.0
                .iter()
                .filter(|binding| {
                    let held = match trigger {
                        Trigger::Key(_) => modifiers == binding.modifiers,
                        _ => modifiers.holds(binding.modifiers),
                    };
                    binding.context == context && binding.trigger == trigger && held
                })
                .max_by_key(|binding| binding.modifiers.count())
                .map(|binding| binding.action)
        })?
    }
}
