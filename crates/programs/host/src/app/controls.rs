//! The controls of the panes' bars: those of each pane's kind for what it
//! shows, how many each bar has, and pressing one.

use super::App;
use crate::kinds::KindControl;
use crate::panel_icon::PanelIcon;
use crate::window_chrome::font_size;
use crate::window_painting;
use panel_protocol::ToPanel;
use std::collections::BTreeMap;
use workbench::open::PaneKey;

impl App {
    /// The controls of the bar of pane `key`: those of its kind whose media
    /// ranges take what it shows, and those for anything.
    pub(super) fn controls_of(&self, key: PaneKey) -> Vec<&KindControl> {
        let Some(identity) = self.workbench.pane(key) else { return Vec::new() };
        let showing = self.panels.get(key).and_then(|process| process.showing.as_ref());
        let media_type = showing.and_then(|(_, media_type)| media_type.as_deref());
        let takes = |control: &&KindControl| {
            control.shows.is_empty()
                || media_type.is_some_and(|media_type| self.opener.concreteness(&control.shows, media_type).is_some())
        };
        self.panels.kinds().controls(&identity.kind).iter().filter(takes).collect()
    }

    /// Counts the controls of every pane, for their bars, and keeps each
    /// pane that has some wide enough for its bar: the menu, its controls
    /// and close.
    pub(super) fn count_controls(&mut self) {
        let keys: Vec<PaneKey> = self.workbench.panes().map(|(key, _)| key).collect();
        let counts: BTreeMap<PaneKey, usize> =
            keys.iter().map(|key| (*key, self.controls_of(*key).len())).filter(|(_, count)| *count > 0).collect();
        let bar = self.chrome.bar_height();
        for key in keys {
            let count = counts.get(&key).copied().unwrap_or(0) as u32;
            self.workbench.set_least_width(key, if count > 0 { bar * (count + 2) } else { 0 });
        }
        for separate in &mut self.separate_windows {
            separate.controls = counts.get(&separate.key).copied().unwrap_or(0);
        }
        self.chrome.controls = counts;
    }

    /// Places the pushpin and the controls of each pane's bar as they are
    /// painted (`window_painting::bar_end`): before its name, so that close
    /// and the name go together; the pushpin only on the tiling's panes.
    pub(super) fn place_bar_ends(&mut self) {
        let Some(font) = self.bar_font.as_deref() else { return };
        let size = font_size(self.chrome.scale);
        let mut panes = std::mem::take(&mut self.chrome.panes);
        for pane in &mut panes {
            let Some(identity) = self.workbench.pane(pane.key) else { continue };
            let tag = pane.has_menu.then(|| self.pane_tag(identity));
            let pinnable = !pane.floating && !pane.separate && pane.has_menu && pane.bar_height > 0;
            let end =
                window_painting::bar_end(pane.rect, pane.bar_height, (pane.has_menu, tag, pinnable), (font, size));
            (pane.controls_right, pane.pin) = (end.controls_right, end.pin);
        }
        self.chrome.panes = panes;
        let mut separate_windows = std::mem::take(&mut self.separate_windows);
        for separate in &mut separate_windows {
            let Some(identity) = self.workbench.pane(separate.key) else { continue };
            let slot = separate.slot();
            let size = font_size(separate.scale);
            let end = window_painting::bar_end(
                slot.rect,
                slot.bar_height,
                (true, Some(self.pane_tag(identity)), false),
                (font, size),
            );
            separate.controls_right = end.controls_right;
        }
        self.separate_windows = separate_windows;
    }

    /// The controls of the bar of pane `key` as they are painted: each
    /// drawing, and whether the panel says it is on.
    pub(super) fn control_views(&self, key: PaneKey) -> Vec<(&PanelIcon, bool)> {
        let on = self.panels.get(key).map_or(&[][..], |process| &process.controls_on[..]);
        self.controls_of(key).into_iter().map(|control| (&control.icon, on.contains(&control.name))).collect()
    }

    /// Tells the panel of pane `key` that the control at `index` of its bar
    /// was pressed.
    pub(super) fn press_control(&mut self, key: PaneKey, index: usize) {
        let Some(name) = self.controls_of(key).get(index).map(|control| control.name.clone()) else { return };
        self.panels.send_to(key, &ToPanel::Control { name });
    }
}
