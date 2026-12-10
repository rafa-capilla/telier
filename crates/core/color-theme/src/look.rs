//! How it looks, in two groups: the base (the backgrounds and the text)
//! and the accent (what stands out). Each is chosen at once, from those
//! ready-made here, for all its parts, and the parts can be changed one by
//! one. Each theme has its own.

use crate::opacity::{Opacities, OpacityPart};
use crate::{Palette, Theme, DARK, LIGHT};
use serde::{Deserialize, Serialize};

/// A ready-made base, a dark and a light palette.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Base {
    /// Neutral greys and blue; in light, cream and caramel.
    #[default]
    Graphite,
    Midnight,
    Glacier,
    Mint,
    Dune,
    Grove,
    Ember,
    Orchid,
}

impl Base {
    pub const ALL: [Base; 8] =
        [Base::Graphite, Base::Midnight, Base::Glacier, Base::Mint, Base::Dune, Base::Grove, Base::Ember, Base::Orchid];

    /// Its name; the light side of graphite is the cream.
    pub fn label(self, theme: Theme) -> &'static str {
        match self {
            Base::Graphite if theme == Theme::Light => "Cream",
            Base::Graphite => "Graphite",
            Base::Midnight => "Midnight",
            Base::Glacier => "Glacier",
            Base::Mint => "Mint",
            Base::Dune => "Dune",
            Base::Grove => "Grove",
            Base::Ember => "Ember",
            Base::Orchid => "Orchid",
        }
    }

    pub fn palette(self, theme: Theme) -> Palette {
        let plain = match theme {
            Theme::Dark => DARK,
            Theme::Light => LIGHT,
        };
        // How far red, green and blue go from the grey.
        let (dark_cast, light_cast) = match self {
            Base::Graphite => return plain,
            Base::Midnight => ([-4, -4, 5], [-2, -1, 5]),
            Base::Glacier => ([-6, 0, 7], [-5, 1, 5]),
            Base::Mint => ([-6, 4, 1], [-8, 4, -1]),
            Base::Dune => ([5, 1, -6], [6, 1, -14]),
            Base::Grove => ([-4, 3, -3], [-3, 3, -5]),
            Base::Ember => ([5, -1, -4], [5, -1, -5]),
            Base::Orchid => ([4, -4, 5], [3, -3, 3]),
        };
        let cast = if theme == Theme::Dark { dark_cast } else { light_cast };
        tinted(plain, cast)
    }
}

/// A colour for what stands out, with a shade for each theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tint {
    Blue,
    Cyan,
    Mint,
    Green,
    Amber,
    Copper,
    Pink,
    Violet,
}

impl Tint {
    pub const ALL: [Tint; 8] =
        [Tint::Blue, Tint::Cyan, Tint::Mint, Tint::Green, Tint::Amber, Tint::Copper, Tint::Pink, Tint::Violet];

    pub fn color(self, theme: Theme) -> u32 {
        let (dark, light) = match self {
            Tint::Blue => (0x5aa0ff, 0x3b76c4),
            Tint::Cyan => (0x6cc7dc, 0x2a7a8a),
            Tint::Mint => (0x66d9b0, 0x1f8064),
            Tint::Green => (0x86c27a, 0x4f7a2a),
            Tint::Amber => (0xe0b050, 0x946600),
            Tint::Copper => (0xd08a52, 0xb5703a),
            Tint::Pink => (0xe08ab8, 0xa8487a),
            Tint::Violet => (0xb294f0, 0x7a55b0),
        };
        if theme == Theme::Dark {
            dark
        } else {
            light
        }
    }
}

impl Theme {
    /// The theme that goes with a background.
    pub fn over(background: u32) -> Self {
        let [_, red, green, blue] = background.to_be_bytes().map(u32::from);
        if 299 * red + 587 * green + 114 * blue > 128_000 {
            Theme::Light
        } else {
            Theme::Dark
        }
    }
}

/// What the base colours, part by part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BasePart {
    Panes,
    Bars,
    Window,
    Text,
}

impl BasePart {
    pub const ALL: [BasePart; 4] = [BasePart::Panes, BasePart::Bars, BasePart::Window, BasePart::Text];
}

/// What the accent colours, part by part: the focused pane, with the
/// selected row and the links; the tabs in front; and where a dragged pane
/// would go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentPart {
    Focus,
    Active,
    Dragging,
}

impl AccentPart {
    pub const ALL: [AccentPart; 3] = [AccentPart::Focus, AccentPart::Active, AccentPart::Dragging];
}

/// The base chosen for each part; the theme's own where there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseParts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panes: Option<Base>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bars: Option<Base>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<Base>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Base>,
}

impl BaseParts {
    pub const NONE: BaseParts = BaseParts { panes: None, bars: None, window: None, text: None };

    pub fn get(&self, part: BasePart) -> Option<Base> {
        match part {
            BasePart::Panes => self.panes,
            BasePart::Bars => self.bars,
            BasePart::Window => self.window,
            BasePart::Text => self.text,
        }
    }

    fn set(&mut self, part: BasePart, choice: Base) {
        let slot = match part {
            BasePart::Panes => &mut self.panes,
            BasePart::Bars => &mut self.bars,
            BasePart::Window => &mut self.window,
            BasePart::Text => &mut self.text,
        };
        *slot = Some(choice);
    }
}

/// The tint chosen for each part; where there is none, that of the
/// configuration or the theme's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccentParts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<Tint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<Tint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dragging: Option<Tint>,
}

impl AccentParts {
    pub const NONE: AccentParts = AccentParts { focus: None, active: None, dragging: None };

    pub fn get(&self, part: AccentPart) -> Option<Tint> {
        match part {
            AccentPart::Focus => self.focus,
            AccentPart::Active => self.active,
            AccentPart::Dragging => self.dragging,
        }
    }

    fn set(&mut self, part: AccentPart, choice: Tint) {
        let slot = match part {
            AccentPart::Focus => &mut self.focus,
            AccentPart::Active => &mut self.active,
            AccentPart::Dragging => &mut self.dragging,
        };
        *slot = Some(choice);
    }
}

/// The colours chosen for a theme, and how opaque some of them are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub base: BaseParts,
    pub accent: AccentParts,
    pub opacity: Opacities,
}

/// The colours chosen, for each theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub dark: Choices,
    pub light: Choices,
}

/// Something to change in the colours of a theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookChange {
    /// Every part of the base, at once.
    Base(Base),
    /// Every part of the accent, at once.
    Accent(Tint),
    BasePart(BasePart, Base),
    AccentPart(AccentPart, Tint),
    /// How opaque a part is, in percent.
    Opacity(OpacityPart, u8),
    /// Back to the configuration's and the theme's own.
    Reset,
}

impl Look {
    /// Nothing chosen.
    pub const NONE: Look = Look { dark: Choices::NONE, light: Choices::NONE };
    /// Nothing chosen, and nothing seen through: the theme as it is.
    pub const OPAQUE: Look = Look { dark: Choices::OPAQUE, light: Choices::OPAQUE };

    pub fn choices(&self, theme: Theme) -> &Choices {
        match theme {
            Theme::Dark => &self.dark,
            Theme::Light => &self.light,
        }
    }

    /// The same as this with `change` made to the colours of `theme`.
    pub fn with(mut self, theme: Theme, change: LookChange) -> Self {
        let choices = match theme {
            Theme::Dark => &mut self.dark,
            Theme::Light => &mut self.light,
        };
        match change {
            LookChange::Base(base) => BasePart::ALL.iter().for_each(|&part| choices.base.set(part, base)),
            LookChange::Accent(tint) => AccentPart::ALL.iter().for_each(|&part| choices.accent.set(part, tint)),
            LookChange::BasePart(part, base) => choices.base.set(part, base),
            LookChange::AccentPart(part, tint) => choices.accent.set(part, tint),
            LookChange::Opacity(part, percent) => choices.opacity.set(part, percent),
            LookChange::Reset => *choices = Choices::NONE,
        }
        self
    }
}

impl Choices {
    pub const NONE: Choices = Choices { base: BaseParts::NONE, accent: AccentParts::NONE, opacity: Opacities::NONE };
    pub const OPAQUE: Choices = Choices { opacity: Opacities::OPAQUE, ..Choices::NONE };

    /// The palette of the base, with the theme's own accent.
    pub(crate) fn base_palette(&self, theme: Theme) -> Palette {
        let mut palette = *theme.palette();
        let from = |part| self.base.get(part).unwrap_or_default().palette(theme);
        let panes = from(BasePart::Panes);
        palette.background = panes.background;
        palette.surface = panes.surface;
        palette.pane_background = panes.pane_background;
        palette.file_background = panes.file_background;
        if palette.background != theme.palette().background {
            palette.selected = selection(palette.background, palette.focus);
        }
        palette.bar = from(BasePart::Bars).bar;
        palette.window = from(BasePart::Window).window;
        (palette.line, palette.drop_outline) = (panes.line, panes.drop_outline);
        let text = from(BasePart::Text);
        (palette.foreground, palette.dim) = (text.foreground, text.dim);
        (palette.bar_foreground, palette.bar_dim) = (text.bar_foreground, text.bar_dim);
        palette
    }

    /// Puts the tints chosen over `palette`.
    pub(crate) fn put_accent(&self, palette: &mut Palette, theme: Theme) {
        for part in AccentPart::ALL {
            if let Some(tint) = self.accent.get(part) {
                part.paint(palette, tint, theme);
            }
        }
    }
}

impl AccentPart {
    fn paint(self, palette: &mut Palette, tint: Tint, theme: Theme) {
        let color = tint.color(theme);
        match self {
            AccentPart::Focus => {
                (palette.focus, palette.accent) = (color, color);
                palette.selected = selection(palette.background, color);
            }
            AccentPart::Active => palette.active = color,
            AccentPart::Dragging => {
                let frame = if (tint, theme) == (Tint::Blue, Theme::Dark) { DARK.drop_frame } else { color };
                (palette.drop_frame, palette.drop_preview, palette.drop_knob) = (frame, color, color);
            }
        }
    }

    /// The colour that says which tint this part has.
    fn mark(self, palette: &Palette) -> u32 {
        match self {
            AccentPart::Focus => palette.focus,
            AccentPart::Active => palette.active,
            AccentPart::Dragging => palette.drop_preview,
        }
    }

    /// The tint this part has in `palette`, if it is one.
    pub fn tint_in(self, palette: &Palette, theme: Theme) -> Option<Tint> {
        Tint::ALL.into_iter().find(|&tint| {
            let mut painted = *palette;
            self.paint(&mut painted, tint, theme);
            self.mark(&painted) == self.mark(palette)
        })
    }
}

pub(crate) fn channels(color: u32) -> [i32; 3] {
    [16, 8, 0].map(|shift| ((color >> shift) & 0xff) as i32)
}

pub(crate) fn from_channels(channels: [i32; 3]) -> u32 {
    channels.iter().fold(0, |color, &channel| (color << 8) | channel.clamp(0, 255) as u32)
}

/// `tint` laid thin over `background`, under a selected row.
fn selection(background: u32, tint: u32) -> u32 {
    let (below, above) = (channels(background), channels(tint));
    from_channels([0, 1, 2].map(|index| (below[index] * 78 + above[index] * 22) / 100))
}

/// `base` with its greys turned towards `cast`, as light as they were.
fn tinted(base: Palette, cast: [i32; 3]) -> Palette {
    let mut palette = base;
    for slot in [
        &mut palette.background,
        &mut palette.surface,
        &mut palette.window,
        &mut palette.pane_background,
        &mut palette.line,
        &mut palette.bar,
        &mut palette.file_background,
        &mut palette.foreground,
        &mut palette.dim,
        &mut palette.bar_foreground,
        &mut palette.bar_dim,
        &mut palette.drop_outline,
    ] {
        let [red, green, blue] = channels(*slot);
        let grey = (red * 30 + green * 59 + blue * 11) / 100;
        *slot = from_channels(cast.map(|offset| grey + offset));
    }
    palette
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contrast ratio of WCAG.
    fn contrast(one: u32, other: u32) -> f64 {
        let luminance = |color: u32| {
            let linear = channels(color).map(|channel| {
                let part = f64::from(channel) / 255.0;
                if part <= 0.03928 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
        };
        let (one, other) = (luminance(one), luminance(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn every_base_reads_well_with_every_accent() {
        for (theme, base) in
            [Theme::Dark, Theme::Light].into_iter().flat_map(|theme| Base::ALL.map(|base| (theme, base)))
        {
            for tint in Tint::ALL {
                let look = Look::NONE.with(theme, LookChange::Base(base)).with(theme, LookChange::Accent(tint));
                let palette = theme.palette_with(&look, &crate::ThemeColors::default());
                for (name, ink, under, least) in [
                    ("text", palette.foreground, palette.background, 7.0),
                    ("text of a selected row", palette.foreground, palette.selected, 4.5),
                    ("text of a bar", palette.bar_foreground, palette.bar, 4.5),
                    ("dim text", palette.dim, palette.background, 3.0),
                    ("accent", palette.accent, palette.background, 3.0),
                ] {
                    let ratio = contrast(ink, under);
                    assert!(ratio >= least, "{base:?} {tint:?} {theme:?}: {name}: {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn nothing_chosen_is_the_theme() {
        for theme in [Theme::Dark, Theme::Light] {
            assert_eq!(theme.palette_with(&Look::OPAQUE, &crate::ThemeColors::default()), *theme.palette());
        }
        for part in AccentPart::ALL {
            assert_eq!(part.tint_in(&DARK, Theme::Dark), Some(Tint::Blue), "{part:?}");
        }
        assert_eq!(AccentPart::Focus.tint_in(&LIGHT, Theme::Light), Some(Tint::Copper));
    }

    #[test]
    fn the_group_sets_every_part_and_a_part_only_itself() {
        let dark = Theme::Dark;
        let mint = Look::OPAQUE.with(dark, LookChange::Base(Base::Mint)).with(dark, LookChange::Accent(Tint::Pink));
        let dune = mint.with(dark, LookChange::BasePart(BasePart::Bars, Base::Dune));
        let mixed = dune.with(dark, LookChange::AccentPart(AccentPart::Active, Tint::Cyan));
        for part in BasePart::ALL {
            assert_eq!(mint.dark.base.get(part), Some(Base::Mint));
            let expected = if part == BasePart::Bars { Base::Dune } else { Base::Mint };
            assert_eq!(mixed.dark.base.get(part), Some(expected));
        }
        let palette = dark.palette_with(&mixed, &crate::ThemeColors::default());
        for part in AccentPart::ALL {
            let expected = if part == AccentPart::Active { Tint::Cyan } else { Tint::Pink };
            assert_eq!(part.tint_in(&palette, dark), Some(expected), "{part:?}");
        }
        assert_eq!((palette.bar, palette.window), (Base::Dune.palette(dark).bar, Base::Mint.palette(dark).window));
        assert_eq!(mixed.light, Choices::OPAQUE);
        assert_eq!(mixed.with(dark, LookChange::Base(Base::Mint)).dark.base, mint.dark.base);
        assert_eq!(mixed.with(dark, LookChange::Reset).dark, Choices::NONE);
    }

    #[test]
    fn the_theme_goes_with_its_background() {
        assert_eq!((Theme::over(DARK.window), Theme::over(LIGHT.window)), (Theme::Dark, Theme::Light));
    }
}
