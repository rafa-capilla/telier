//! The shortcuts of the keyboard: the key bindings of the table by what
//! they do where, with names to save and change them by and labels for the
//! settings, and the keys chosen for them instead of the default ones.

use super::bindings::{Action, Binding, Bindings, Context, Modifiers, Trigger};
use panel_protocol::{KeyChord, Shortcut, ShortcutChange};
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;
use workbench::geometry::Edge;

impl Context {
    /// Its name, to save and change what is bound in it by.
    pub fn name(self) -> &'static str {
        match self {
            Context::Window => "window",
            Context::WindowBorder => "window_border",
            Context::TitleBar => "title_bar",
            Context::MinimizeButton => "minimize_button",
            Context::MaximizeButton => "maximize_button",
            Context::CloseButton => "close_button",
            Context::ProgramMenuButton => "program_menu_button",
            Context::ThemeButton => "theme_button",
            Context::SettingsButton => "settings_button",
            Context::Tabs => "tabs",
            Context::ProjectTab => "project_tab",
            Context::WorkspaceTab => "workspace_tab",
            Context::TabClose => "tab_close",
            Context::ProjectPlus => "project_plus",
            Context::WorkspacePlus => "workspace_plus",
            Context::NewPane => "new_pane",
            Context::SideBarEdge => "side_bar_edge",
            Context::Workspace => "workspace",
            Context::Divider => "divider",
            Context::Hole => "hole",
            Context::HoleSide => "hole_side",
            Context::Pane => "pane",
            Context::PaneBar => "pane_bar",
            Context::SeparateBar => "separate_bar",
            Context::PaneMenuButton => "pane_menu_button",
            Context::PaneCloseButton => "pane_close_button",
            Context::PaneControl => "pane_control",
            Context::PanePin => "pane_pin",
            Context::FloatGrip => "float_grip",
            Context::PaneContent => "pane_content",
            Context::Navigation => "navigation",
        }
    }

    /// Where it is, as the user reads it.
    pub fn label(self) -> &'static str {
        match self {
            Context::Window => "Anywhere",
            Context::Navigation => "While navigating",
            Context::Tabs => "On a tab",
            Context::ProjectPlus => "On the + of projects",
            Context::WorkspacePlus => "On the + of workspaces",
            Context::NewPane => "On a new pane",
            Context::WindowBorder => "On the window's border",
            Context::TitleBar => "On the title bar",
            Context::MinimizeButton | Context::MaximizeButton | Context::CloseButton => "On the window's buttons",
            Context::ProgramMenuButton | Context::ThemeButton | Context::SettingsButton => "On the window's buttons",
            Context::ProjectTab | Context::WorkspaceTab | Context::TabClose => "On a tab",
            Context::SideBarEdge => "On the side bar's edge",
            Context::Workspace => "In the workspace",
            Context::Divider => "On a divider",
            Context::Hole | Context::HoleSide => "On a hole",
            Context::Pane | Context::PaneContent => "In a pane",
            Context::PaneBar | Context::SeparateBar => "On a pane's bar",
            Context::PaneMenuButton | Context::PaneCloseButton | Context::PaneControl | Context::PanePin => {
                "On a pane's buttons"
            }
            Context::FloatGrip => "On a floating pane's corner",
        }
    }
}

/// The name of a side, as the keys move towards it.
fn towards(edge: Edge) -> &'static str {
    match edge {
        Edge::Top => "up",
        Edge::Bottom => "down",
        Edge::Left => "left",
        Edge::Right => "right",
    }
}

/// The pane or line at a side, as the user reads it.
fn beside(edge: Edge) -> &'static str {
    match edge {
        Edge::Top => "above",
        Edge::Bottom => "below",
        Edge::Left => "on the left",
        Edge::Right => "on the right",
    }
}

impl Action {
    /// Its name, to save and change its keys by.
    pub fn name(self) -> String {
        let name = match self {
            Action::MinimizeWindow => "window.minimize",
            Action::MaximizeWindow => "window.maximize",
            Action::Quit => "window.close",
            Action::MoveWindow => "window.move",
            Action::ResizeWindow => "window.resize",
            Action::WindowMenu => "window.menu",
            Action::ProgramMenu => "program.menu",
            Action::NextTheme => "theme.next",
            Action::ProjectsMenu => "projects.menu",
            Action::ShowTab => "tab.show",
            Action::RenameTab => "tab.rename",
            Action::CloseTab => "tab.close",
            Action::ReorderTabs => "tab.reorder",
            Action::NewWorkspace => "workspace.new",
            Action::FocusPane => "pane.focus",
            Action::ClosePane => "pane.close",
            Action::PaneMenu => "pane.menu",
            Action::PressControl => "pane.control",
            Action::TogglePin => "pane.pin",
            Action::MovePane => "pane.move",
            Action::ResizeFloating => "pane.resize",
            Action::NewPane => "pane.new",
            Action::NewPaneAfterAll => "pane.new_last",
            Action::PlaceNewPane => "pane.place_new",
            Action::PickNewPane => "pane.pick_new",
            Action::MoveDivider => "divider.move",
            Action::MoveDividerPiece => "divider.move_piece",
            Action::EqualizeDivider => "divider.equalize",
            Action::PickInHole => "hole.pick",
            Action::FillHole => "hole.fill",
            Action::ResizeSideBar => "side_bar.resize",
            Action::OpenSettings => "settings.open",
            Action::Navigate => "navigation.start",
            Action::EnterPane => "navigation.enter",
            Action::PassKey => "navigation.pass_key",
            Action::FocusTowards(edge) => return format!("focus.{}", towards(edge)),
            Action::FillHoleTowards(edge) => return format!("hole.fill_{}", towards(edge)),
            Action::MoveDividerTowards(edge) => return format!("divider.move_{}", towards(edge)),
            Action::MoveDividerPieceTowards(edge) => return format!("divider.move_piece_{}", towards(edge)),
        };
        name.to_string()
    }

    /// What it does, as the user reads it.
    pub fn label(self) -> String {
        let label = match self {
            Action::MinimizeWindow => "Minimize the window",
            Action::MaximizeWindow => "Maximize the window",
            Action::Quit => "Close the window",
            Action::MoveWindow => "Move the window",
            Action::ResizeWindow => "Resize the window",
            Action::WindowMenu => "The window's menu",
            Action::ProgramMenu => "The program's menu",
            Action::NextTheme => "Next theme",
            Action::ProjectsMenu => "Open a project",
            Action::ShowTab => "Show it",
            Action::RenameTab => "Rename it",
            Action::CloseTab => "Close it",
            Action::ReorderTabs => "Reorder the tabs",
            Action::NewWorkspace => "New workspace",
            Action::FocusPane => "Focus the pane",
            Action::ClosePane => "Close the pane",
            Action::PaneMenu => "The pane's menu",
            Action::PressControl => "Press the button",
            Action::TogglePin => "Pin or unpin the pane",
            Action::MovePane => "Move the pane",
            Action::ResizeFloating => "Resize the pane",
            Action::NewPane => "Open it beside the focus",
            Action::NewPaneAfterAll => "Open it",
            Action::PlaceNewPane => "Place it",
            Action::PickNewPane => "New pane",
            Action::MoveDivider => "Move the line",
            Action::MoveDividerPiece => "Move its piece",
            Action::EqualizeDivider => "Equal sizes",
            Action::PickInHole => "New pane in it",
            Action::FillHole => "Fill it",
            Action::ResizeSideBar => "Resize the side bar",
            Action::OpenSettings => "Settings",
            Action::Navigate => "Navigate the panes",
            Action::EnterPane => "Enter the pane",
            Action::PassKey => "Back, sending the key",
            Action::FocusTowards(edge) => return format!("Go to the pane {}", beside(edge)),
            Action::FillHoleTowards(edge) => return format!("Fill the hole {}", beside(edge)),
            Action::MoveDividerTowards(edge) => return format!("Move the line {}", beside(edge)),
            Action::MoveDividerPieceTowards(edge) => return format!("Move the piece of line {}", beside(edge)),
        };
        label.to_string()
    }
}

/// The keys chosen for a shortcut instead of its default ones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenKeys {
    pub context: String,
    pub action: String,
    #[serde(default)]
    pub keys: Vec<KeyChord>,
}

/// The keys chosen for the shortcuts, each instead of its default ones.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutKeys {
    #[serde(default, rename = "shortcut")]
    pub chosen: Vec<ChosenKeys>,
}

impl ShortcutKeys {
    pub fn change(&mut self, change: ShortcutChange) {
        let (context, action) = match &change {
            ShortcutChange::Set { context, action, .. } | ShortcutChange::Reset { context, action } => {
                (context.clone(), action.clone())
            }
            ShortcutChange::ResetAll => return self.chosen.clear(),
        };
        self.chosen.retain(|chosen| chosen.context != context || chosen.action != action);
        if let ShortcutChange::Set { mut keys, .. } = change {
            let mut seen = Vec::new();
            keys.retain(|chord| {
                !seen.contains(chord) && code_of(chord).is_some() && {
                    seen.push(chord.clone());
                    true
                }
            });
            self.chosen.push(ChosenKeys { context, action, keys });
        }
    }
}

/// The key of `chord`, if it is one winit knows.
fn code_of(chord: &KeyChord) -> Option<KeyCode> {
    serde_json::from_value(serde_json::Value::String(chord.code.clone())).ok()
}

fn chord_of(code: KeyCode, modifiers: Modifiers) -> KeyChord {
    let name = crate::keys::code(&winit::keyboard::PhysicalKey::Code(code)).unwrap_or_default();
    KeyChord { code: name, ctrl: modifiers.ctrl, alt: modifiers.alt, shift: modifiers.shift }
}

/// What a shortcut is: where, and what it does.
type Place = (Context, Action);

impl Bindings {
    /// What the keys do where, each once, in the order of the table.
    fn shortcut_places(&self) -> Vec<Place> {
        let mut places: Vec<Place> = Vec::new();
        for binding in &self.0 {
            let (Trigger::Key(_), Some(action)) = (binding.trigger, binding.action) else { continue };
            if !places.contains(&(binding.context, action)) {
                places.push((binding.context, action));
            }
        }
        places
    }

    /// The keys of the shortcut at `place`.
    fn keys_of(&self, (context, action): Place) -> Vec<KeyChord> {
        let keys = self.0.iter().filter(|binding| binding.context == context && binding.action == Some(action));
        keys.filter_map(|binding| match binding.trigger {
            Trigger::Key(code) => Some(chord_of(code, binding.modifiers)),
            _ => None,
        })
        .collect()
    }

    /// The default table with the keys chosen instead of the default ones
    /// of those shortcuts; what is unknown is left out.
    pub fn with_keys(chosen: &ShortcutKeys) -> Bindings {
        let mut bindings = Bindings::default();
        for place @ (context, action) in bindings.shortcut_places() {
            let name = action.name();
            let Some(keys) = chosen.chosen.iter().find(|keys| keys.context == context.name() && keys.action == name)
            else {
                continue;
            };
            let is_key = |binding: &Binding| matches!(binding.trigger, Trigger::Key(_));
            bindings
                .0
                .retain(|binding| !(is_key(binding) && (binding.context, binding.action) == (place.0, Some(place.1))));
            for chord in &keys.keys {
                let Some(code) = code_of(chord) else { continue };
                let modifiers = Modifiers { shift: chord.shift, ctrl: chord.ctrl, alt: chord.alt };
                bindings.0.push(Binding { context, trigger: Trigger::Key(code), modifiers, action: Some(action) });
            }
        }
        bindings
    }

    /// The shortcuts, grouped by where they work, as the settings show
    /// them: all that there are by default, also those left without keys.
    pub fn shortcuts(&self) -> Vec<Shortcut> {
        let defaults = Bindings::default();
        let mut places = defaults.shortcut_places();
        // Grouped by where, in the order each place first comes.
        let contexts: Vec<Context> = places.iter().fold(Vec::new(), |mut contexts, (context, _)| {
            if !contexts.contains(context) {
                contexts.push(*context);
            }
            contexts
        });
        places.sort_by_key(|(context, _)| contexts.iter().position(|known| known == context));
        places
            .into_iter()
            .map(|place @ (context, action)| {
                let keys = self.keys_of(place);
                Shortcut {
                    context: context.name().into(),
                    context_label: context.label().into(),
                    action: action.name(),
                    label: action.label(),
                    changed: keys != defaults.keys_of(place),
                    keys,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(code: &str, ctrl: bool, shift: bool) -> KeyChord {
        KeyChord { code: code.into(), ctrl, alt: false, shift }
    }

    #[test]
    fn every_shortcut_has_its_own_name() {
        let shortcuts = Bindings::default().shortcuts();
        let mut names: Vec<(&str, &str)> =
            shortcuts.iter().map(|shortcut| (shortcut.context.as_str(), shortcut.action.as_str())).collect();
        assert!(shortcuts.iter().all(|shortcut| !shortcut.changed && !shortcut.keys.is_empty()));
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        // Grouped: a place comes back only right after itself.
        let mut seen: Vec<&str> = Vec::new();
        for shortcut in &shortcuts {
            if seen.last() != Some(&shortcut.context.as_str()) {
                assert!(!seen.contains(&shortcut.context.as_str()), "{}", shortcut.context);
                seen.push(&shortcut.context);
            }
        }
        let navigate = shortcuts.iter().find(|shortcut| shortcut.action == "navigation.start").unwrap();
        assert_eq!(
            (navigate.context.as_str(), navigate.keys.clone()),
            ("window", vec![chord("Backspace", true, true)])
        );
        let up = shortcuts.iter().find(|shortcut| shortcut.action == "focus.up" && shortcut.context == "navigation");
        assert_eq!(up.unwrap().keys, [chord("KeyW", false, false), chord("ArrowUp", false, false)]);
    }

    #[test]
    fn chosen_keys_take_the_place_of_the_default_ones() {
        let mut chosen = ShortcutKeys::default();
        let set = |keys| ShortcutChange::Set { context: "window".into(), action: "navigation.start".into(), keys };
        chosen.change(set(vec![
            chord("KeyG", true, false),
            chord("KeyG", true, false),
            chord("Nothing", false, false),
        ]));
        let bindings = Bindings::with_keys(&chosen);
        let window = [Context::Window];
        let find = |code, modifiers| bindings.find(&window, Trigger::Key(code), modifiers);
        assert_eq!(find(KeyCode::KeyG, Modifiers::CTRL), Some(Action::Navigate));
        assert_eq!(find(KeyCode::Backspace, Modifiers::CTRL_SHIFT), None);
        let shortcuts = bindings.shortcuts();
        let navigate = shortcuts.iter().find(|shortcut| shortcut.action == "navigation.start").unwrap();
        assert_eq!((navigate.keys.clone(), navigate.changed), (vec![chord("KeyG", true, false)], true));
        // With none, it is still there to be given some.
        chosen.change(set(vec![]));
        let shortcuts = Bindings::with_keys(&chosen).shortcuts();
        assert!(shortcuts.iter().any(|shortcut| shortcut.action == "navigation.start" && shortcut.keys.is_empty()));
        chosen.change(ShortcutChange::Reset { context: "window".into(), action: "navigation.start".into() });
        assert_eq!(chosen, ShortcutKeys::default());
        chosen.change(set(vec![]));
        chosen.change(ShortcutChange::ResetAll);
        assert_eq!(chosen, ShortcutKeys::default());
    }

    #[test]
    fn keys_round_trip_in_their_file() {
        let mut chosen = ShortcutKeys::default();
        let keys = vec![chord("KeyN", true, true)];
        chosen.change(ShortcutChange::Set { context: "navigation".into(), action: "pane.pick_new".into(), keys });
        let text = toml::to_string(&chosen).unwrap();
        assert_eq!(toml::from_str::<ShortcutKeys>(&text).unwrap(), chosen);
    }
}
