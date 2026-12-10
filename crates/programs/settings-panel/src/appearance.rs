//! The page of how the window looks: each setting a row of choices with
//! the one in use marked, and a slider for the parts that can be seen
//! through.

use super::{Hit, Measures, SettingsPanel};
use color_theme::{AccentPart, Base, BasePart, LookChange, Opacities, OpacityPart, Theme, ThemeColors, Tint};
use panel_toolkit::{Edge, SettingsChange, WindowSettings};
use pixel_canvas::{blend, centred_baseline, Canvas};

const SIDES: [(Edge, &str); 4] =
    [(Edge::Top, "Top"), (Edge::Bottom, "Bottom"), (Edge::Left, "Left"), (Edge::Right, "Right")];

/// How a choice is shown: its label; the name of a base, painted with it;
/// or a square of a base or of a tint.
#[derive(Clone, Copy)]
pub(super) enum Sample {
    Text(&'static str),
    Base(Base),
    BaseSquare(Base),
    Tint(Tint),
}

impl Sample {
    pub(super) fn label(self, theme: Theme) -> &'static str {
        match self {
            Sample::Text(label) => label,
            Sample::Base(base) => base.label(theme),
            Sample::BaseSquare(_) | Sample::Tint(_) => "",
        }
    }
}

/// A choice of a setting: how it looks, and what it changes.
pub(super) struct Choice {
    pub(super) sample: Sample,
    pub(super) change: SettingsChange,
}

/// How a row is placed: a group is set apart from what is above, and its
/// parts go indented under it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Level {
    Plain,
    Group,
    Part,
}

pub(super) fn opacity_change(part: OpacityPart, percent: u8) -> SettingsChange {
    SettingsChange { look: Some(LookChange::Opacity(part, percent)), ..SettingsChange::default() }
}

/// What tells the tint of an accent part apart, and how opaque it is.
fn opacity_of(part: AccentPart) -> OpacityPart {
    match part {
        AccentPart::Focus => OpacityPart::ActivePane,
        AccentPart::Active => OpacityPart::ActiveTab,
        AccentPart::Dragging => OpacityPart::DragAndDropArea,
    }
}

/// A setting: its label, its choices and, after them, the slider of its
/// opacity if it can be seen through.
pub(super) struct Setting {
    pub(super) label: &'static str,
    pub(super) level: Level,
    pub(super) choices: Vec<Choice>,
    pub(super) slider: Option<OpacityPart>,
}

/// The opacity at `x` along a slider from `left`, `width` wide.
pub(super) fn opacity_at(x: i32, left: i32, width: i32) -> u8 {
    let width = width.max(1);
    let along = (x - left).clamp(0, width);
    ((along * 100 + width / 2) / width) as u8
}

pub(super) fn settings() -> Vec<Setting> {
    let sides = |change: fn(Edge) -> SettingsChange| {
        SIDES.iter().map(|&(edge, label)| Choice { sample: Sample::Text(label), change: change(edge) }).collect()
    };
    let look =
        |sample, change| Choice { sample, change: SettingsChange { look: Some(change), ..SettingsChange::default() } };
    let themes = [Theme::Dark, Theme::Light].map(|theme| Choice {
        sample: Sample::Text(theme.label()),
        change: SettingsChange { theme: Some(theme), ..SettingsChange::default() },
    });
    let system = Choice {
        sample: Sample::Text("System"),
        change: SettingsChange { follows_system: Some(true), ..SettingsChange::default() },
    };
    let row = |label, level, choices| Setting { label, level, choices, slider: None };
    let base_part = |label, part, slider| {
        let choices = Base::ALL.map(|base| look(Sample::BaseSquare(base), LookChange::BasePart(part, base)));
        Setting { slider, ..row(label, Level::Part, choices.into()) }
    };
    let accent_part = |label, part| {
        let choices = Tint::ALL.map(|tint| look(Sample::Tint(tint), LookChange::AccentPart(part, tint)));
        Setting { slider: Some(opacity_of(part)), ..row(label, Level::Part, choices.into()) }
    };
    let bases = Base::ALL.map(|base| look(Sample::Base(base), LookChange::Base(base)));
    let accents = Tint::ALL.map(|tint| look(Sample::Tint(tint), LookChange::Accent(tint)));
    let tabs = sides(|edge| SettingsChange { tabs: Some(edge), ..SettingsChange::default() });
    let new_panes = sides(|edge| SettingsChange { new_panes: Some(edge), ..SettingsChange::default() });
    let corners = [(true, "Rounded"), (false, "Square")].map(|(rounded, label)| Choice {
        sample: Sample::Text(label),
        change: SettingsChange { rounded: Some(rounded), ..SettingsChange::default() },
    });
    vec![
        row("Theme", Level::Plain, themes.into_iter().chain([system]).collect()),
        row("Tabs", Level::Plain, tabs),
        row("New panes", Level::Plain, new_panes),
        row("Corners", Level::Plain, corners.into()),
        row("Base color", Level::Group, bases.into()),
        base_part("Pane background", BasePart::Panes, Some(OpacityPart::PaneBackground)),
        base_part("Bar background", BasePart::Bars, Some(OpacityPart::BarBackground)),
        base_part("Window background", BasePart::Window, None),
        base_part("Text", BasePart::Text, None),
        row("Accent color", Level::Group, accents.into()),
        accent_part("Active pane", AccentPart::Focus),
        accent_part("Active tab", AccentPart::Active),
        accent_part("Drag and drop area", AccentPart::Dragging),
        row("Colors", Level::Group, vec![look(Sample::Text("Reset"), LookChange::Reset)]),
    ]
}

/// Whether `change` is what the settings already are.
/// A group has the colour that all its parts have, if it is the same.
pub(super) fn is_current(change: &SettingsChange, settings: &WindowSettings) -> bool {
    let theme = settings.theme;
    let choices = settings.look.choices(theme);
    let has_base = |part, base| choices.base.get(part).unwrap_or_default() == base;
    // A tint not chosen is told from the colours as they are before they
    // are seen through, without the configuration's.
    let mut opaque = settings.look;
    for choices in [&mut opaque.dark, &mut opaque.light] {
        choices.opacity = Opacities::OPAQUE;
    }
    let unseen = theme.palette_with(&opaque, &ThemeColors::default());
    let has_tint =
        |part: AccentPart, tint| choices.accent.get(part).or_else(|| part.tint_in(&unseen, theme)) == Some(tint);
    let look = change.look.is_none_or(|change| match change {
        LookChange::Base(base) => BasePart::ALL.iter().all(|&part| has_base(part, base)),
        LookChange::Accent(tint) => AccentPart::ALL.iter().all(|&part| has_tint(part, tint)),
        LookChange::BasePart(part, base) => has_base(part, base),
        LookChange::AccentPart(part, tint) => has_tint(part, tint),
        LookChange::Opacity(part, percent) => choices.opacity.get(part) == percent,
        LookChange::Reset => false,
    });
    look && change.theme.is_none_or(|chosen| chosen == theme && !settings.follows_system)
        && change.follows_system.is_none_or(|follows| follows == settings.follows_system)
        && change.tabs.is_none_or(|tabs| tabs == settings.tabs)
        && change.new_panes.is_none_or(|new_panes| new_panes == settings.new_panes)
        && change.rounded.is_none_or(|rounded| rounded == settings.rounded)
}

impl SettingsPanel {
    /// Paints the page from `y` down; returns where it ends.
    pub(super) fn draw_appearance(
        &mut self,
        canvas: &mut Canvas,
        measures: &Measures,
        current: &WindowSettings,
        mut y: i32,
    ) -> i32 {
        let Measures { font, palette, size, row_height, baseline, padding, gap, .. } = *measures;
        let pixels = |logical| measures.pixels(logical);
        let label_width = pixels(175.0);
        for (setting_index, setting) in self.appearance.iter().enumerate() {
            if setting.level == Level::Group {
                y += row_height / 3;
            }
            let (indent, ink) = match setting.level {
                Level::Part => (pixels(16.0), palette.dim),
                Level::Plain | Level::Group => (0, palette.foreground),
            };
            canvas.text(font, size, padding + indent, y + baseline, ink, setting.label);
            let mut x = padding + label_width;
            for (choice_index, choice) in setting.choices.iter().enumerate() {
                let width = match choice.sample {
                    Sample::Tint(_) | Sample::BaseSquare(_) => row_height - gap,
                    sample => Canvas::text_width(font, size, sample.label(current.theme)) + pixels(24.0),
                };
                // Onto another line if it does not fit in this one.
                if x + width > canvas.width as i32 - padding && x > padding + label_width {
                    x = padding + label_width;
                    y += row_height;
                }
                let (top, height) = (y + gap / 2, row_height - gap);
                let is_hovered = self.hovered == Some(Hit::Choice(setting_index, choice_index));
                let in_use = is_current(&choice.change, current);
                let (fill, ink) = match (in_use, is_hovered) {
                    (true, _) => (blend(palette.background, palette.accent, 60), palette.accent),
                    (false, true) => (palette.selected, palette.foreground),
                    (false, false) => (palette.surface, palette.foreground),
                };
                let (fill, ink) = match choice.sample {
                    Sample::Text(_) => (fill, ink),
                    Sample::Base(base) | Sample::BaseSquare(base) => {
                        let own = base.palette(current.theme);
                        (own.line, own.foreground)
                    }
                    Sample::Tint(tint) => (tint.color(current.theme), palette.foreground),
                };
                let edge = pixels(2.0).max(1);
                if !matches!(choice.sample, Sample::Text(_)) && (in_use || is_hovered) {
                    let frame = if in_use { palette.foreground } else { palette.dim };
                    canvas.rect(x - edge, top - edge, width + 2 * edge, height + 2 * edge, frame);
                }
                canvas.rect(x, top, width, height, fill);
                let text_baseline = top + centred_baseline(font, size, height);
                canvas.text(font, size, x + pixels(12.0), text_baseline, ink, choice.sample.label(current.theme));
                self.hits.push(((x, top, width, height), Hit::Choice(setting_index, choice_index)));
                x += width + gap;
            }
            if let Some(part) = setting.slider {
                x += pixels(16.0);
                let width = (canvas.width as i32 - padding - x - pixels(60.0)).clamp(pixels(60.0), pixels(180.0));
                let percent = current.look.choices(current.theme).opacity.get(part);
                let filled = width * i32::from(percent) / 100;
                let (track, knob) = (pixels(4.0).max(2), pixels(12.0));
                let middle = y + row_height / 2;
                canvas.rect(x, middle - track / 2, width, track, palette.surface);
                canvas.rect(x, middle - track / 2, filled, track, palette.accent);
                let dragged = self.dragging.is_some_and(|(dragged, _)| dragged == setting_index);
                let knob_color = if dragged { palette.accent } else { palette.foreground };
                canvas.rect(x + filled - knob / 2, middle - knob / 2, knob, knob, knob_color);
                let label = format!("{percent}%");
                canvas.text(font, size, x + width + pixels(14.0), y + baseline, palette.dim, &label);
                self.sliders.push((x, width, y, y + row_height, setting_index));
            }
            y += row_height;
        }
        y
    }
}
