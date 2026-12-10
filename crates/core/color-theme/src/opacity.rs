//! How opaque some colours are over what is under them, each on its own:
//! the backgrounds of the panes and of the bars over the window, the canvas
//! under everything, floating panes included; and the marks of the accent
//! over what they mark. Text, lines and links stay as they are.

use crate::look::{channels, from_channels};
use crate::Palette;
use serde::{Deserialize, Serialize};

/// What can be seen through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpacityPart {
    PaneBackground,
    BarBackground,
    /// The frame of the focused pane, and the selected row.
    ActivePane,
    /// The line under the tabs in front.
    ActiveTab,
    DragAndDropArea,
}

impl OpacityPart {
    pub const ALL: [OpacityPart; 5] = [
        OpacityPart::PaneBackground,
        OpacityPart::BarBackground,
        OpacityPart::ActivePane,
        OpacityPart::ActiveTab,
        OpacityPart::DragAndDropArea,
    ];

    /// Its opacity until one is chosen: the accent, half seen through.
    pub fn by_default(self) -> u8 {
        match self {
            OpacityPart::PaneBackground | OpacityPart::BarBackground => 100,
            OpacityPart::ActivePane | OpacityPart::ActiveTab | OpacityPart::DragAndDropArea => 50,
        }
    }
}

/// The opacity chosen for each part, in percent; where there is none, its
/// own by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opacities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pane_background: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_background: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_pane: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drag_and_drop_area: Option<u8>,
}

impl Opacities {
    pub const NONE: Opacities = Opacities {
        pane_background: None,
        bar_background: None,
        active_pane: None,
        active_tab: None,
        drag_and_drop_area: None,
    };

    pub fn get(&self, part: OpacityPart) -> u8 {
        let chosen = match part {
            OpacityPart::PaneBackground => self.pane_background,
            OpacityPart::BarBackground => self.bar_background,
            OpacityPart::ActivePane => self.active_pane,
            OpacityPart::ActiveTab => self.active_tab,
            OpacityPart::DragAndDropArea => self.drag_and_drop_area,
        };
        chosen.unwrap_or(part.by_default())
    }

    /// Everything opaque.
    pub const OPAQUE: Opacities = Opacities {
        pane_background: Some(100),
        bar_background: Some(100),
        active_pane: Some(100),
        active_tab: Some(100),
        drag_and_drop_area: Some(100),
    };

    pub(crate) fn set(&mut self, part: OpacityPart, percent: u8) {
        let slot = match part {
            OpacityPart::PaneBackground => &mut self.pane_background,
            OpacityPart::BarBackground => &mut self.bar_background,
            OpacityPart::ActivePane => &mut self.active_pane,
            OpacityPart::ActiveTab => &mut self.active_tab,
            OpacityPart::DragAndDropArea => &mut self.drag_and_drop_area,
        };
        *slot = Some(percent.min(100));
    }

    /// Lays each part over what is under it, as opaque as chosen.
    pub(crate) fn put(&self, palette: &mut Palette) {
        let window = palette.window;
        let panes = self.get(OpacityPart::PaneBackground);
        for slot in [
            &mut palette.background,
            &mut palette.surface,
            &mut palette.pane_background,
            &mut palette.file_background,
            &mut palette.selected,
        ] {
            *slot = mix(window, *slot, panes);
        }
        palette.bar = mix(window, palette.bar, self.get(OpacityPart::BarBackground));
        let (background, bar) = (palette.background, palette.bar);
        let active_pane = self.get(OpacityPart::ActivePane);
        palette.focus = mix(window, palette.focus, active_pane);
        palette.selected = mix(background, palette.selected, active_pane);
        palette.active = mix(bar, palette.active, self.get(OpacityPart::ActiveTab));
        let dragging = self.get(OpacityPart::DragAndDropArea);
        for slot in [&mut palette.drop_frame, &mut palette.drop_preview, &mut palette.drop_knob] {
            *slot = mix(background, *slot, dragging);
        }
    }
}

/// `above` laid over `below`, `opacity` percent of it.
pub(crate) fn mix(below: u32, above: u32, opacity: u8) -> u32 {
    let (below, above, opacity) = (channels(below), channels(above), i32::from(opacity.min(100)));
    from_channels([0, 1, 2].map(|index| (below[index] * (100 - opacity) + above[index] * opacity + 50) / 100))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Base, Look, LookChange, Theme, ThemeColors, Tint, DARK};

    #[test]
    fn each_part_is_laid_over_what_is_under_it_on_its_own() {
        let dark = Theme::Dark;
        let colors = ThemeColors::default();
        let chosen = Look::OPAQUE.with(dark, LookChange::Base(Base::Ember)).with(dark, LookChange::Accent(Tint::Pink));
        let full = dark.palette_with(&chosen, &colors);
        let with = |part, percent| dark.palette_with(&chosen.with(dark, LookChange::Opacity(part, percent)), &colors);
        assert_eq!(with(OpacityPart::PaneBackground, 100), full);
        let half = with(OpacityPart::PaneBackground, 50);
        assert_eq!((half.background, half.bar), (mix(full.window, full.background, 50), full.bar));
        assert_eq!((half.foreground, half.line, half.focus), (full.foreground, full.line, full.focus));
        let half = with(OpacityPart::BarBackground, 50);
        assert_eq!((half.background, half.bar), (full.background, mix(full.window, full.bar, 50)));
        let half = with(OpacityPart::ActivePane, 50);
        assert_eq!((half.focus, half.active), (mix(full.window, full.focus, 50), full.active));
        assert_eq!((half.selected, half.accent), (mix(full.background, full.selected, 50), full.accent));
        let half = with(OpacityPart::ActiveTab, 50);
        assert_eq!((half.active, half.focus), (mix(full.bar, full.active, 50), full.focus));
        let half = with(OpacityPart::DragAndDropArea, 50);
        assert_eq!((half.drop_preview, half.focus), (mix(full.background, full.drop_preview, 50), full.focus));
        let none = OpacityPart::ALL.iter().fold(chosen, |look, &part| look.with(dark, LookChange::Opacity(part, 0)));
        let clear = dark.palette_with(&none, &colors);
        assert_eq!((clear.background, clear.bar, clear.focus), (full.window, full.window, full.window));
        assert_eq!(clear.foreground, full.foreground);
        assert_eq!(none.with(dark, LookChange::Reset).dark, Look::NONE.dark);
        let by_default = dark.palette_with(&Look::NONE, &colors);
        assert_eq!((by_default.focus, by_default.bar), (mix(DARK.window, DARK.focus, 50), DARK.bar));
        assert_eq!(
            chosen
                .with(dark, LookChange::Opacity(OpacityPart::ActiveTab, 200))
                .dark
                .opacity
                .get(OpacityPart::ActiveTab),
            100
        );
    }
}
