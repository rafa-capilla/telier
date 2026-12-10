use super::appearance::{is_current, opacity_at, settings, Sample};
use super::keys::{is_taken, keys_with};
use color_theme::{Base, BasePart, Look, LookChange, OpacityPart, Theme, Tint};
use panel_protocol::{KeyChord, Shortcut};
use panel_toolkit::{Edge, WindowSettings};

#[test]
fn each_setting_shows_what_is_in_use() {
    let look = Look::NONE
        .with(Theme::Dark, LookChange::Base(Base::Dune))
        .with(Theme::Dark, LookChange::BasePart(BasePart::Bars, Base::Mint))
        .with(Theme::Dark, LookChange::Accent(Tint::Pink))
        .with(Theme::Dark, LookChange::Opacity(OpacityPart::ActiveTab, 50));
    let current = WindowSettings {
        theme: Theme::Dark,
        look,
        tabs: Edge::Left,
        new_panes: Edge::Top,
        rounded: true,
        follows_system: false,
        shortcuts: Vec::new(),
    };
    for setting in settings() {
        let in_use: Vec<String> = setting
            .choices
            .iter()
            .filter(|choice| is_current(&choice.change, &current))
            .map(|choice| match choice.sample {
                Sample::Tint(tint) => format!("{tint:?}"),
                Sample::BaseSquare(base) => base.label(Theme::Dark).to_string(),
                sample => sample.label(Theme::Dark).to_string(),
            })
            .collect();
        let expected: &[&str] = match setting.label {
            "Theme" => &["Dark"],
            "Tabs" => &["Left"],
            "New panes" => &["Top"],
            "Corners" => &["Rounded"],
            // Its parts are mixed.
            "Base color" | "Colors" => &[],
            "Bar background" => &["Mint"],
            "Pane background" | "Window background" | "Text" => &["Dune"],
            _ => &["Pink"],
        };
        assert_eq!(in_use, expected, "{}", setting.label);
    }
}

#[test]
fn a_slider_goes_from_nothing_to_all() {
    assert_eq!(opacity_at(-5, 10, 160), 0);
    assert_eq!(opacity_at(10, 10, 160), 0);
    assert_eq!(opacity_at(90, 10, 160), 50);
    assert_eq!(opacity_at(400, 10, 160), 100);
}

fn chord(code: &str) -> KeyChord {
    KeyChord { code: code.into(), ctrl: true, alt: false, shift: false }
}

fn shortcut(context: &str, keys: &[&str]) -> Shortcut {
    Shortcut {
        context: context.into(),
        context_label: String::new(),
        action: "pane.close".into(),
        label: String::new(),
        keys: keys.iter().map(|code| chord(code)).collect(),
        changed: false,
    }
}

#[test]
fn a_key_recorded_takes_its_place_or_goes_after() {
    let close = shortcut("navigation", &["KeyA", "KeyB"]);
    assert_eq!(keys_with(&close, Some(1), chord("KeyC")), [chord("KeyA"), chord("KeyC")]);
    assert_eq!(keys_with(&close, None, chord("KeyC")), [chord("KeyA"), chord("KeyB"), chord("KeyC")]);
}

#[test]
fn a_key_is_taken_by_another_shortcut_only_where_it_works() {
    let shortcuts =
        [shortcut("navigation", &["KeyA"]), shortcut("navigation", &["KeyA", "KeyB"]), shortcut("window", &["KeyB"])];
    assert!(is_taken(&shortcuts, 0, &chord("KeyA")));
    assert!(!is_taken(&shortcuts, 1, &chord("KeyB")));
    assert!(!is_taken(&shortcuts, 2, &chord("KeyB")));
}
