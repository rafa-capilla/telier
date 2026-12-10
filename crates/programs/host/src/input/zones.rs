//! What is under the pointer, as a zone with what it is about, and the
//! contexts it is in, from the most general to the most concrete.

use super::bindings::Context;
use crate::window_chrome::{ChromeHit, CornerButton, ShownPane, TabLevel, WindowChrome};
use crate::window_layout::{BarButton, WindowBorder};
use workbench::geometry::Edge;
use workbench::open::PaneKey;
use workbench::tiling::DividerHandle;

/// How something in the window gets the focus, and with it the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMeans {
    /// Pressing on it with the mouse.
    Click,
    /// Moving to it with the keys.
    Keys,
}

/// The part of the window under the pointer, and what it is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Zone {
    /// A side or corner of the window, with telier's own frame.
    WindowBorder(WindowBorder),
    /// Minimize, maximize or close, by their index.
    WindowButton(usize),
    /// A button of the corner at the left of the bar on top.
    CornerButton(CornerButton),
    Tab(TabLevel, usize),
    TabClose(TabLevel, usize),
    TabPlus(TabLevel),
    /// A new pane of the kind at this index.
    NewPane(usize),
    /// The `+` of a hole, by its index.
    Hole(usize),
    /// The arrow in a hole from a side whose panes can take it.
    HoleSide(usize, Edge),
    /// The free part of the title bar.
    TitleBar,
    /// The strip that resizes the side bar.
    SideBarEdge,
    Divider(DividerHandle),
    /// The corner of a floating pane that resizes it.
    FloatGrip(ShownPane),
    PaneBarButton(PaneKey, BarButton),
    PaneBar(ShownPane),
    PaneContent(PaneKey),
}

/// The zone at `(x, y)`; `border` is the side of the window there, if it
/// resizes it. With the dialog open, out of it only the window's frame.
pub fn zone_at(chrome: &WindowChrome, border: Option<WindowBorder>, x: f64, y: f64) -> Option<Zone> {
    let zone = any_zone_at(chrome, border, x, y)?;
    let of_the_frame = matches!(zone, Zone::WindowBorder(_) | Zone::WindowButton(_) | Zone::TitleBar);
    (of_the_frame || !chrome.outside_dialog(x, y)).then_some(zone)
}

fn any_zone_at(chrome: &WindowChrome, border: Option<WindowBorder>, x: f64, y: f64) -> Option<Zone> {
    if let Some(border) = border {
        return Some(Zone::WindowBorder(border));
    }
    if let Some(hit) = chrome.hit(x, y) {
        return Some(Zone::from(hit));
    }
    if chrome.on_title_bar(x, y) {
        return Some(Zone::TitleBar);
    }
    if chrome.on_side_bar_divider(x, y) {
        return Some(Zone::SideBarEdge);
    }
    if let Some(divider) = chrome.divider_at(x, y) {
        return Some(Zone::Divider(divider.handle.clone()));
    }
    if let Some(&pane) = chrome.grip_at(x, y) {
        return Some(Zone::FloatGrip(pane));
    }
    if let Some((key, button)) = chrome.bar_button_at(x, y) {
        return Some(Zone::PaneBarButton(key, button));
    }
    let pane = *chrome.pane_at(x, y)?;
    Some(match y < pane.content_top() {
        true => Zone::PaneBar(pane),
        false => Zone::PaneContent(pane.key),
    })
}

impl From<ChromeHit> for Zone {
    fn from(hit: ChromeHit) -> Zone {
        match hit {
            ChromeHit::WindowButton(index) => Zone::WindowButton(index),
            ChromeHit::CornerButton(button) => Zone::CornerButton(button),
            ChromeHit::Tab(level, index) => Zone::Tab(level, index),
            ChromeHit::Close(level, index) => Zone::TabClose(level, index),
            ChromeHit::Plus(level) => Zone::TabPlus(level),
            ChromeHit::NewPane(index) => Zone::NewPane(index),
            ChromeHit::Hole(index) => Zone::Hole(index),
            ChromeHit::HoleSide(index, edge) => Zone::HoleSide(index, edge),
        }
    }
}

impl Zone {
    /// How it gets the focus. What gets it by no means, or not by a click,
    /// only does on a click what it is for. The holes are reached with
    /// the keys as part of the tiling.
    pub fn focused_by(&self) -> &'static [FocusMeans] {
        match self {
            Zone::PaneBar(_) | Zone::PaneContent(_) | Zone::FloatGrip(_) => &[FocusMeans::Click, FocusMeans::Keys],
            Zone::Tab(..) | Zone::TabPlus(_) | Zone::NewPane(_) => &[FocusMeans::Keys],
            Zone::WindowBorder(_)
            | Zone::WindowButton(_)
            | Zone::CornerButton(_)
            | Zone::TabClose(..)
            | Zone::Hole(_)
            | Zone::HoleSide(..)
            | Zone::TitleBar
            | Zone::SideBarEdge
            | Zone::Divider(_)
            | Zone::PaneBarButton(..) => &[],
        }
    }

    /// Whether the keys, coming from outside the row of those like it,
    /// go to the first of them rather than to the nearest.
    pub fn entered_at_first(&self) -> bool {
        match self {
            Zone::NewPane(_) => true,
            Zone::PaneBar(_)
            | Zone::PaneContent(_)
            | Zone::FloatGrip(_)
            | Zone::Tab(..)
            | Zone::TabPlus(_)
            | Zone::WindowBorder(_)
            | Zone::WindowButton(_)
            | Zone::CornerButton(_)
            | Zone::TabClose(..)
            | Zone::Hole(_)
            | Zone::HoleSide(..)
            | Zone::TitleBar
            | Zone::SideBarEdge
            | Zone::Divider(_)
            | Zone::PaneBarButton(..) => false,
        }
    }

    /// The contexts the zone is in, from the most general to its own.
    pub fn contexts(&self) -> Vec<Context> {
        let own = match self {
            Zone::WindowBorder(_) => Context::WindowBorder,
            Zone::WindowButton(0) => Context::MinimizeButton,
            Zone::WindowButton(1) => Context::MaximizeButton,
            Zone::WindowButton(_) => Context::CloseButton,
            Zone::CornerButton(CornerButton::ProgramMenu) => Context::ProgramMenuButton,
            Zone::CornerButton(CornerButton::Theme) => Context::ThemeButton,
            Zone::CornerButton(CornerButton::Settings) => Context::SettingsButton,
            Zone::Tab(TabLevel::Project, _) => Context::ProjectTab,
            Zone::Tab(TabLevel::Workspace(_), _) => Context::WorkspaceTab,
            Zone::TabClose(..) => Context::TabClose,
            Zone::TabPlus(TabLevel::Project) => Context::ProjectPlus,
            Zone::TabPlus(TabLevel::Workspace(_)) => Context::WorkspacePlus,
            Zone::NewPane(_) => Context::NewPane,
            Zone::Hole(_) => Context::Hole,
            Zone::HoleSide(..) => Context::HoleSide,
            Zone::TitleBar => Context::TitleBar,
            Zone::SideBarEdge => Context::SideBarEdge,
            Zone::Divider(_) => Context::Divider,
            Zone::FloatGrip(_) => Context::FloatGrip,
            Zone::PaneBarButton(_, BarButton::Menu) => Context::PaneMenuButton,
            Zone::PaneBarButton(_, BarButton::Close) => Context::PaneCloseButton,
            Zone::PaneBarButton(_, BarButton::Control(_)) => Context::PaneControl,
            Zone::PaneBarButton(_, BarButton::Pin) => Context::PanePin,
            Zone::PaneBar(pane) if pane.separate => Context::SeparateBar,
            Zone::PaneBar(_) => Context::PaneBar,
            Zone::PaneContent(_) => Context::PaneContent,
        };
        let between: &[Context] = match own {
            Context::ProjectTab | Context::WorkspaceTab | Context::TabClose => &[Context::Tabs],
            Context::Hole | Context::HoleSide | Context::Divider => &[Context::Workspace],
            Context::PaneMenuButton | Context::PaneCloseButton | Context::PaneControl | Context::PanePin => {
                &[Context::Workspace, Context::Pane, Context::PaneBar]
            }
            Context::PaneBar | Context::PaneContent | Context::FloatGrip => &[Context::Workspace, Context::Pane],
            Context::SeparateBar => &[Context::Pane, Context::PaneBar],
            _ => &[],
        };
        std::iter::once(Context::Window).chain(between.iter().copied()).chain([own]).collect()
    }
}
