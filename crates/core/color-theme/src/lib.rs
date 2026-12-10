//! The look of telier: dark or light. The host chooses it, remembers it
//! between runs, puts the user's colours over it (`[theme.dark]`,
//! `[theme.light]` in the configuration) and sends the resulting palette to
//! each panel in `pane.configure`: the host is the only one that reads the
//! colours, so a change reaches every panel at once.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

mod look;
mod opacity;
mod syntax;

pub use look::{AccentPart, AccentParts, Base, BasePart, BaseParts, Choices, Look, LookChange, Tint};
pub use opacity::{Opacities, OpacityPart};
pub use syntax::SyntaxInk;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub fn palette(self) -> &'static Palette {
        match self {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }

    /// The palette of `look` for this theme, with the user's colours over
    /// the base and under the accent chosen; a colour that cannot be read is
    /// reported and left out.
    pub fn palette_with(self, look: &Look, user: &ThemeColors) -> Palette {
        let mut palette = look.choices(self).base_palette(self);
        let colors = match self {
            Theme::Dark => &user.dark,
            Theme::Light => &user.light,
        };
        for (name, value, slot) in [
            ("focus", &colors.focus, &mut palette.focus),
            ("active", &colors.active, &mut palette.active),
            ("selected", &colors.selected, &mut palette.selected),
            ("accent", &colors.accent, &mut palette.accent),
            ("drop_frame", &colors.drop_frame, &mut palette.drop_frame),
            ("drop_preview", &colors.drop_preview, &mut palette.drop_preview),
            ("drop_knob", &colors.drop_knob, &mut palette.drop_knob),
            ("drop_outline", &colors.drop_outline, &mut palette.drop_outline),
        ] {
            let Some(written) = value else { continue };
            match parse_color(written) {
                Some(color) => *slot = color,
                None => eprintln!("telier: ignoring the {name} colour '{written}': it is written #rrggbb"),
            }
        }
        if let Some(ansi) = &colors.ansi {
            if ansi.len() > 16 {
                eprintln!("telier: the ansi colours are 16; ignoring the rest");
            }
            for (index, written) in ansi.iter().take(16).enumerate() {
                match parse_color(written) {
                    Some(color) => palette.ansi[index] = color,
                    None => eprintln!("telier: ignoring ansi colour {index} '{written}': it is written #rrggbb"),
                }
            }
        }
        look.choices(self).put_accent(&mut palette, self);
        look.choices(self).opacity.put(&mut palette);
        palette
    }

    pub fn label(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
        }
    }
}

/// The colours the user sets, per theme, in the configuration:
///
/// ```toml
/// [theme.dark]
/// focus = "#5aa0ff"   # frame of the focused pane, mark of the selected row
/// active = "#5aa0ff"  # line under the tabs in front
/// selected = "#314056"  # under the selected row
/// accent = "#5aa0ff"  # links and what stands out
/// # Dragging a pane: the frames along the edges of the pane under it, where
/// # it would go, and the half-discs that put it along a whole row.
/// drop_frame = "#2f7dff"
/// drop_preview = "#5aa0ff"
/// drop_knob = "#5aa0ff"
/// # Held still a moment, how the other panes would end, outlined.
/// drop_outline = "#9aa6bc"
/// # The terminal's 16 colours: black, red, green, yellow, blue, magenta,
/// # cyan, white, and their bright ones; as many as given, from the first.
/// ansi = ["#1d1f21", "#cc6666"]
/// [theme.light]
/// focus = "#b5703a"
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ThemeColors {
    pub dark: Colors,
    pub light: Colors,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub focus: Option<String>,
    pub active: Option<String>,
    pub selected: Option<String>,
    pub accent: Option<String>,
    pub drop_frame: Option<String>,
    pub drop_preview: Option<String>,
    pub drop_knob: Option<String>,
    pub drop_outline: Option<String>,
    pub ansi: Option<Vec<String>>,
}

/// What is under the pointer, or chosen without the focus: `behind`, a
/// step towards `ink`, what is written on it.
pub fn highlight(behind: u32, ink: u32) -> u32 {
    let channel = |color: u32, shift: u32| (color >> shift) & 0xff;
    [16, 8, 0].iter().fold(0, |color, &shift| {
        let (below, above) = (channel(behind, shift), channel(ink, shift));
        (color << 8) | ((below * 86 + above * 14) / 100)
    })
}

/// `#rrggbb` (or without `#`) as 0xRRGGBB.
pub fn parse_color(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten()
}

/// The colours of a theme, as 0xRRGGBB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    /// What a panel paints under its content.
    pub background: u32,
    pub foreground: u32,
    pub dim: u32,
    pub accent: u32,
    /// The frame of the focused pane and the mark of the selected row.
    pub focus: u32,
    /// The line under the tabs in front.
    pub active: u32,
    /// Dragging a pane: the frames along the edges of the pane under it,
    /// where it would go, and the half-discs that put it along a whole row.
    pub drop_frame: u32,
    pub drop_preview: u32,
    pub drop_knob: u32,
    /// Held still a moment while dragging, how the other panes would end.
    pub drop_outline: u32,
    /// Under the selected row of a list or a menu.
    pub selected: u32,
    pub error: u32,
    /// A panel's own bars and boxes, a step away from `background`.
    pub surface: u32,
    /// The host: around and between the panes, under a pane before its
    /// first frame, the bars of the panes and of the workspaces, their
    /// text, and the bar of the projects.
    pub window: u32,
    pub pane_background: u32,
    /// Lines: outlines, separators, rules.
    pub line: u32,
    pub bar: u32,
    pub bar_foreground: u32,
    pub bar_dim: u32,
    /// Diffs: file headers, added and removed lines, hunk headers.
    pub file_background: u32,
    pub added_background: u32,
    pub removed_background: u32,
    pub added_foreground: u32,
    pub removed_foreground: u32,
    pub hunk_foreground: u32,
    /// The terminal's 16 colours: black, red, green, yellow, blue, magenta,
    /// cyan and white, then their bright ones.
    pub ansi: [u32; 16],
}

impl Default for Palette {
    fn default() -> Self {
        DARK
    }
}

/// Neutral greys in clear steps, and blue.
pub const DARK: Palette = Palette {
    background: 0x262627,
    foreground: 0xd6d6d7,
    dim: 0x969699,
    accent: 0x5aa0ff,
    focus: 0x5aa0ff,
    active: 0x5aa0ff,
    drop_frame: 0x2f7dff,
    drop_preview: 0x5aa0ff,
    drop_knob: 0x5aa0ff,
    drop_outline: 0x9aa6bc,
    selected: 0x314056,
    error: 0xff7a7a,
    surface: 0x2f2f30,
    window: 0x1e1e1f,
    pane_background: 0x2f2f30,
    line: 0x454547,
    bar: 0x373738,
    bar_foreground: 0xc6c6c8,
    bar_dim: 0x969699,
    file_background: 0x353537,
    added_background: 0x1d3324,
    removed_background: 0x3d2027,
    added_foreground: 0x7ad08a,
    removed_foreground: 0xe8838f,
    hunk_foreground: 0x82a8e0,
    ansi: [
        0x3c3c3e, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6, //
        0x666666, 0xd54e53, 0xb9ca4a, 0xe7c547, 0x7aa6da, 0xc397d8, 0x70c0b1, 0xeaeaea,
    ],
};

/// Cream, not white: warm paper tones with brown ink.
pub const LIGHT: Palette = Palette {
    background: 0xfaf4e6,
    foreground: 0x3a342a,
    dim: 0x8c826e,
    accent: 0x3b76c4,
    focus: 0xb5703a,
    active: 0xb5703a,
    drop_frame: 0xc45a14,
    drop_preview: 0x3b76c4,
    drop_knob: 0x3b76c4,
    drop_outline: 0x8c826e,
    selected: 0xece1c8,
    error: 0xb8432f,
    surface: 0xf2e9d5,
    window: 0xefe6d1,
    pane_background: 0xf5eedd,
    line: 0xd8cbae,
    bar: 0xe8ddc4,
    bar_foreground: 0x463e31,
    bar_dim: 0x8c826e,
    file_background: 0xece2ca,
    added_background: 0xdfeacd,
    removed_background: 0xf3dbd0,
    added_foreground: 0x3f7a3a,
    removed_foreground: 0xa8413c,
    hunk_foreground: 0x3b6aa8,
    // Ink on paper: dark enough to read on cream, white and bright white
    // included.
    ansi: [
        0x3a342a, 0xb8432f, 0x4f7a2a, 0x946600, 0x2f62a8, 0x8a4a9a, 0x2a7a7a, 0x8c826e, //
        0x6b6253, 0xcf5038, 0x5e9132, 0xae7b00, 0x3b76c4, 0xa05cb0, 0x358f8f, 0x5a5244,
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_highlight_is_a_step_from_behind_towards_the_ink() {
        assert_eq!(highlight(0x000000, 0x646464), 0x0e0e0e);
        assert_eq!(highlight(0x373738, 0x373738), 0x373738);
    }

    #[test]
    fn user_colours_go_over_the_theme() {
        assert_eq!(parse_color("#B5703a"), Some(0xb5703a));
        assert_eq!(parse_color("b5703a"), Some(0xb5703a));
        assert_eq!(parse_color("#fff"), None);
        assert_eq!(parse_color("#gggggg"), None);
        let user = ThemeColors {
            light: Colors {
                focus: Some("#112233".into()),
                active: Some("blue".into()),
                selected: Some("#010203".into()),
                accent: Some("#040506".into()),
                drop_frame: Some("#445566".into()),
                ansi: Some(vec!["#000001".into(), "nope".into()]),
                ..Default::default()
            },
            ..Default::default()
        };
        let palette = Theme::Light.palette_with(&Look::OPAQUE, &user);
        assert_eq!((palette.focus, palette.active), (0x112233, LIGHT.active));
        assert_eq!((palette.selected, palette.accent), (0x010203, 0x040506));
        assert_eq!((palette.drop_frame, palette.drop_knob), (0x445566, LIGHT.drop_knob));
        assert_eq!(&palette.ansi[..3], &[0x000001, LIGHT.ansi[1], LIGHT.ansi[2]]);
        assert_eq!(Theme::Dark.palette_with(&Look::OPAQUE, &user), DARK);
        // What is chosen in the settings goes over the configuration; the
        // links go with the active pane.
        let look = Look::OPAQUE
            .with(Theme::Light, LookChange::Base(Base::Dune))
            .with(Theme::Light, LookChange::AccentPart(AccentPart::Focus, Tint::Green));
        let palette = Theme::Light.palette_with(&look, &user);
        let green = Tint::Green.color(Theme::Light);
        assert_eq!((palette.focus, palette.accent, palette.active), (green, green, LIGHT.active));
    }
}
