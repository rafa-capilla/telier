//! The page of the shortcuts of the keyboard: grouped by where they work,
//! each with its keys as keycaps. A click on one records the keys pressed
//! next in its place, `+` records one more, the `×` over its corner takes
//! one away, and «Reset» gives back the default ones.

use super::{Hit, Measures, SettingsPanel};
use panel_protocol::{KeyChord, KeyInput, Shortcut, ShortcutChange, ToHost};
use panel_toolkit::{Bus, SettingsChange};
use pixel_canvas::{blend, centred_baseline, Canvas, Corners};

/// The shortcut being recorded, and which of its keys: none, one more.
pub(super) type Recording = (usize, Option<usize>);

/// The keys of `shortcut` with `chord` in the place of `which`, or after
/// them; the host keeps each once.
pub(super) fn keys_with(shortcut: &Shortcut, which: Option<usize>, chord: KeyChord) -> Vec<KeyChord> {
    let mut keys = shortcut.keys.clone();
    match which.filter(|&which| which < keys.len()) {
        Some(which) => keys[which] = chord,
        None => keys.push(chord),
    }
    keys
}

/// Whether `chord` of `shortcuts[index]` is also the key of another
/// shortcut where it works.
pub(super) fn is_taken(shortcuts: &[Shortcut], index: usize, chord: &KeyChord) -> bool {
    let context = &shortcuts[index].context;
    shortcuts
        .iter()
        .enumerate()
        .any(|(other, shortcut)| other != index && shortcut.context == *context && shortcut.keys.contains(chord))
}

fn set(shortcut: &Shortcut, keys: Vec<KeyChord>) -> ShortcutChange {
    ShortcutChange::Set { context: shortcut.context.clone(), action: shortcut.action.clone(), keys }
}

fn ask(bus: &mut Bus, change: ShortcutChange) {
    bus.ask(&ToHost::SettingsSet(SettingsChange { shortcut: Some(change), ..SettingsChange::default() }));
}

impl SettingsPanel {
    fn shortcuts(&self) -> &[Shortcut] {
        self.current.as_ref().map_or(&[], |current| &current.shortcuts)
    }

    /// Starts recording keys for `recording`: the host gives them all.
    fn record(&mut self, recording: Recording, bus: &mut Bus) {
        self.recording = Some(recording);
        bus.ask(&ToHost::KeysGrab { grab: true });
    }

    /// Stops recording, if it was; true if it was.
    pub(super) fn stop_recording(&mut self, bus: &mut Bus) -> bool {
        let was = self.recording.take().is_some();
        if was {
            bus.ask(&ToHost::KeysGrab { grab: false });
        }
        was
    }

    /// A click on what the page shows.
    pub(super) fn press_on_keys(&mut self, hit: Hit, bus: &mut Bus) {
        let shortcuts = self.shortcuts();
        match hit {
            Hit::Chord(index, which) => self.record((index, Some(which)), bus),
            Hit::AddChord(index) => self.record((index, None), bus),
            Hit::RemoveChord(index, which) => {
                let Some(shortcut) = shortcuts.get(index) else { return };
                let mut keys = shortcut.keys.clone();
                if which < keys.len() {
                    keys.remove(which);
                }
                ask(bus, set(shortcut, keys));
            }
            Hit::ResetShortcut(index) => {
                let Some(shortcut) = shortcuts.get(index) else { return };
                let (context, action) = (shortcut.context.clone(), shortcut.action.clone());
                ask(bus, ShortcutChange::Reset { context, action });
            }
            Hit::ResetAll => ask(bus, ShortcutChange::ResetAll),
            Hit::Page(_) | Hit::Choice(..) => {}
        }
    }

    /// A key while recording: Escape alone stops, and any other with its
    /// modifiers takes the place it was recorded for.
    pub(super) fn recording_key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        let Some((index, which)) = self.recording else { return false };
        let plain = !(key.ctrl || key.alt || key.shift || key.meta);
        if key.code.as_deref() == Some("Escape") && plain {
            return self.stop_recording(bus);
        }
        let Some(chord) = key.chord() else { return false };
        let Some(shortcut) = self.shortcuts().get(index) else { return self.stop_recording(bus) };
        let change = set(shortcut, keys_with(shortcut, which, chord));
        self.stop_recording(bus);
        ask(bus, change);
        true
    }

    /// Paints the page from `y` down; returns where it ends.
    pub(super) fn draw_keys(&mut self, canvas: &mut Canvas, measures: &Measures, mut y: i32) -> i32 {
        let Measures { font, palette, size, small, row_height, baseline, padding, .. } = *measures;
        let pixels = |logical| measures.pixels(logical);
        let shortcuts = self.current.as_ref().map(|current| current.shortcuts.clone()).unwrap_or_default();
        let right = canvas.width as i32 - padding;
        let hint = "Click a key to change it, + to add one; Escape stops recording.";
        canvas.text(font, small, padding, y + baseline, palette.dim, hint);
        if shortcuts.iter().any(|shortcut| shortcut.changed) {
            let area = self.text_button(canvas, measures, (right, y), "Reset all", Hit::ResetAll);
            self.hits.push((area, Hit::ResetAll));
        }
        y += row_height;
        let indent = pixels(16.0);
        let label_width =
            shortcuts.iter().map(|shortcut| Canvas::text_width(font, size, &shortcut.label)).max().unwrap_or(0);
        let keys_left = padding + indent + label_width + pixels(32.0);
        let mut context = None;
        for (index, shortcut) in shortcuts.iter().enumerate() {
            if context != Some(&shortcut.context) {
                context = Some(&shortcut.context);
                y += row_height / 2;
                canvas.text(font, small, padding, y + baseline, palette.dim, &shortcut.context_label.to_uppercase());
                y += row_height;
                canvas.rect(padding, y - pixels(5.0), right - padding, pixels(1.0).max(1), palette.line);
            }
            let ink = if shortcut.changed { palette.accent } else { palette.foreground };
            canvas.text(font, size, padding + indent, y + baseline, ink, &shortcut.label);
            let mut x = keys_left;
            for (which, chord) in shortcut.keys.iter().enumerate() {
                if which > 0 {
                    let gap = pixels(8.0);
                    x += gap + canvas.text(font, small, x + gap, y + baseline, palette.dim, "or") + gap;
                }
                if self.recording == Some((index, Some(which))) {
                    x = self.recording_cap(canvas, measures, (x, y));
                    continue;
                }
                let on_it = |hit| self.hovered == Some(hit);
                let hovered = on_it(Hit::Chord(index, which)) || on_it(Hit::RemoveChord(index, which));
                let taken = is_taken(&shortcuts, index, chord);
                let start = x;
                for (part_index, part) in chord.parts().iter().enumerate() {
                    if part_index > 0 {
                        x += pixels(3.0);
                    }
                    x = keycap(canvas, measures, (x, y), part, (hovered, taken));
                }
                // With the pointer on it, its × over its corner, which
                // goes first to be found first.
                if hovered {
                    let radius = pixels(7.0);
                    let centre = (x - pixels(2.0), y + (row_height - cap_height(measures)) / 2 + pixels(1.0));
                    let lit = on_it(Hit::RemoveChord(index, which));
                    let color = if lit { palette.error } else { palette.dim };
                    canvas.disc((centre.0 as f32, centre.1 as f32), radius as f32, color);
                    let badge = (centre.0 - radius, centre.1 - radius, 2 * radius, 2 * radius);
                    canvas.centred_text(font, small, badge, palette.background, "×");
                    self.hits.push((badge, Hit::RemoveChord(index, which)));
                }
                self.hits.push(((start, y, x - start, row_height), Hit::Chord(index, which)));
            }
            x += pixels(10.0);
            if self.recording == Some((index, None)) {
                x = self.recording_cap(canvas, measures, (x, y));
            } else {
                let hovered = self.hovered == Some(Hit::AddChord(index));
                let end = keycap(canvas, measures, (x, y), "+", (hovered, false));
                self.hits.push(((x, y, end - x, row_height), Hit::AddChord(index)));
                x = end;
            }
            if shortcut.changed {
                let area = self.text_button(
                    canvas,
                    measures,
                    (right.max(x + pixels(60.0)), y),
                    "Reset",
                    Hit::ResetShortcut(index),
                );
                self.hits.push((area, Hit::ResetShortcut(index)));
            }
            y += row_height;
        }
        y + row_height / 2
    }

    /// A button of text ending at `right`, dim and lit with the pointer on
    /// it; where it is.
    fn text_button(
        &self,
        canvas: &mut Canvas,
        measures: &Measures,
        (right, y): (i32, i32),
        label: &str,
        hit: Hit,
    ) -> (i32, i32, i32, i32) {
        let Measures { font, palette, small, row_height, baseline, .. } = *measures;
        let width = Canvas::text_width(font, small, label);
        let color = if self.hovered == Some(hit) { palette.accent } else { palette.dim };
        canvas.text(font, small, right - width, y + baseline, color, label);
        (right - width, y, width, row_height)
    }

    /// The cap that waits for the keys; where it ends.
    fn recording_cap(&self, canvas: &mut Canvas, measures: &Measures, (x, y): (i32, i32)) -> i32 {
        let Measures { font, palette, small, row_height, .. } = *measures;
        let label = "Press keys…";
        let (height, inset) = (cap_height(measures), measures.pixels(10.0));
        let top = y + (row_height - height) / 2;
        let width = Canvas::text_width(font, small, label) + 2 * inset;
        let radius = measures.pixels(5.0);
        canvas.rounded_rect((x, top, width, height), radius, Corners::ALL, palette.accent);
        let border = measures.pixels(1.5).max(1);
        let fill = blend(palette.background, palette.accent, 40);
        canvas.rounded_rect(
            (x + border, top + border, width - 2 * border, height - 2 * border),
            radius - border,
            Corners::ALL,
            fill,
        );
        canvas.text(font, small, x + inset, top + centred_baseline(font, small, height), palette.accent, label);
        x + width
    }
}

fn cap_height(measures: &Measures) -> i32 {
    measures.row_height - measures.pixels(8.0)
}

/// A key drawn as a keycap at `x` in the row at `y`, lit if `hovered` and
/// with its text in the colour of errors if `taken`; where it ends.
fn keycap(
    canvas: &mut Canvas,
    measures: &Measures,
    (x, y): (i32, i32),
    label: &str,
    (hovered, taken): (bool, bool),
) -> i32 {
    let Measures { font, palette, small, row_height, .. } = *measures;
    let height = cap_height(measures);
    let top = y + (row_height - height) / 2;
    let inset = measures.pixels(8.0);
    let width = (Canvas::text_width(font, small, label) + 2 * inset).max(height);
    let radius = measures.pixels(5.0);
    let depth = measures.pixels(2.0).max(1);
    // Its side, under it, and its face.
    canvas.rounded_rect((x, top, width, height), radius, Corners::ALL, palette.line);
    let face = if hovered { palette.selected } else { palette.surface };
    canvas.rounded_rect((x, top, width, height - depth), radius, Corners::ALL, face);
    let ink = if taken { palette.error } else { palette.foreground };
    canvas.centred_text(font, small, (x, top, width, height - depth), ink, label);
    x + width
}
