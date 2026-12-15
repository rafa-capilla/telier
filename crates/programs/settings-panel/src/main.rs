//! Settings panel: the window's settings, in pages chosen by the tabs at
//! its top. It shows what the host says they are and asks the host to
//! change them; the host applies and saves them, and tells it back. Opened
//! from the program's menu, floating over the workspace.

mod appearance;
mod keys;

use appearance::Setting;
use color_theme::Palette;
use panel_protocol::{KeyInput, ToHost};
use panel_toolkit::{Bus, DrawContext, MouseAction, MouseButton, MouseInput, PanelApp, WindowSettings};
use pixel_canvas::{centred_baseline, Area, Canvas, ScrollBar, ScrollBarPointer, Typeface};

/// A page of the settings, with its tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Appearance,
    Keys,
}

impl Page {
    const ALL: [Page; 2] = [Page::Appearance, Page::Keys];

    fn label(self) -> &'static str {
        match self {
            Page::Appearance => "Appearance",
            Page::Keys => "Keys",
        }
    }
}

/// What can be pressed where it was drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Page(Page),
    /// A choice of a setting of the appearance.
    Choice(usize, usize),
    /// A key of a shortcut, its ×, and its `+`.
    Chord(usize, usize),
    RemoveChord(usize, usize),
    AddChord(usize),
    ResetShortcut(usize),
    ResetAll,
}

/// The sizes and colours that the pages are drawn with.
#[derive(Clone, Copy)]
struct Measures<'a> {
    font: &'a dyn Typeface,
    palette: &'a Palette,
    scale: f32,
    size: f32,
    small: f32,
    row_height: i32,
    /// From the top of a row.
    baseline: i32,
    padding: i32,
    gap: i32,
}

impl Measures<'_> {
    fn pixels(&self, logical: f32) -> i32 {
        (logical * self.scale).round() as i32
    }
}

/// Where a slider was drawn: its track's left and width, its row's top and
/// bottom, and which setting it is.
type SliderHit = (i32, i32, i32, i32, usize);

struct SettingsPanel {
    page: Page,
    appearance: Vec<Setting>,
    /// What the host says the settings are; none until it does.
    current: Option<WindowSettings>,
    hovered: Option<Hit>,
    hits: Vec<(Area, Hit)>,
    /// How high the tabs are: what is under them scrolls.
    tabs_height: i32,
    sliders: Vec<SliderHit>,
    /// The slider being dragged, and the opacity last asked for.
    dragging: Option<(usize, u8)>,
    recording: Option<keys::Recording>,
    /// How far down it is scrolled, and how far it can be, in pixels.
    scrolled: i32,
    reach: i32,
    row_height: i32,
    /// The bar counts pixels.
    scroll_bar: ScrollBarPointer,
}

impl SettingsPanel {
    fn hit_at(&self, x: f64, y: f64) -> Option<Hit> {
        let (x, y) = (x as i32, y as i32);
        let on_tabs = y < self.tabs_height;
        self.hits
            .iter()
            .filter(|(_, hit)| matches!(hit, Hit::Page(_)) == on_tabs)
            .find(|((left, top, width, height), _)| x >= *left && x < left + width && y >= *top && y < top + height)
            .map(|(_, hit)| *hit)
    }

    /// A press on a slider starts dragging it, and dragging one asks for
    /// the opacity under the pointer; whether it is being dragged.
    fn slide(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        let (x, y) = (mouse.x as i32, mouse.y as i32);
        match mouse.action {
            MouseAction::Press if mouse.button == Some(MouseButton::Left) => {
                let reach = self.row_height / 2;
                let slider = self
                    .sliders
                    .iter()
                    .find(|hit| x >= hit.0 - reach && x < hit.0 + hit.1 + reach && y >= hit.2 && y < hit.3);
                if let Some(&(_, _, _, _, setting)) = slider {
                    self.dragging = Some((setting, 0));
                }
            }
            MouseAction::Release => self.dragging = None,
            MouseAction::Move | MouseAction::Press => {}
        }
        let Some((setting, asked)) = self.dragging else { return false };
        let Some(&(left, width, ..)) = self.sliders.iter().find(|hit| hit.4 == setting) else { return false };
        let Some(part) = self.appearance[setting].slider else { return false };
        let percent = appearance::opacity_at(x, left, width);
        if percent != asked {
            self.dragging = Some((setting, percent));
            bus.ask(&ToHost::SettingsSet(appearance::opacity_change(part, percent)));
        }
        true
    }

    /// Paints the tabs of the pages over the top.
    fn draw_tabs(&mut self, canvas: &mut Canvas, measures: &Measures) {
        let Measures { font, palette, size, padding, .. } = *measures;
        let height = self.tabs_height;
        canvas.rect(0, 0, canvas.width as i32, height, palette.background);
        canvas.rect(
            0,
            height - measures.pixels(1.0).max(1),
            canvas.width as i32,
            measures.pixels(1.0).max(1),
            palette.line,
        );
        let (inset, underline) = (measures.pixels(14.0), measures.pixels(2.0).max(2));
        let mut x = padding - inset;
        for page in Page::ALL {
            let width = Canvas::text_width(font, size, page.label()) + 2 * inset;
            let ink = match (page == self.page, self.hovered == Some(Hit::Page(page))) {
                (true, _) | (false, true) => palette.foreground,
                (false, false) => palette.dim,
            };
            canvas.text(font, size, x + inset, centred_baseline(font, size, height), ink, page.label());
            if page == self.page {
                canvas.rect(x + inset / 2, height - underline, width - inset, underline, palette.accent);
            }
            self.hits.push(((x, 0, width, height), Hit::Page(page)));
            x += width;
        }
    }
}

impl PanelApp for SettingsPanel {
    fn watches_settings(&self) -> bool {
        true
    }

    fn settings(&mut self, settings: &WindowSettings) -> bool {
        self.current = Some(settings.clone());
        true
    }

    fn mouse(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        if let Some(first) = self.scroll_bar.pointer(mouse.x, mouse.y, mouse.holds_left()) {
            self.scrolled = i32::try_from(first).unwrap_or(i32::MAX).clamp(0, self.reach);
            return true;
        }
        if self.slide(mouse, bus) {
            return true;
        }
        let at = self.hit_at(mouse.x, mouse.y);
        match mouse.action {
            MouseAction::Move if at != self.hovered => self.hovered = at,
            MouseAction::Press if mouse.button == Some(MouseButton::Left) => {
                let stopped = self.stop_recording(bus);
                let Some(hit) = at else { return stopped };
                match hit {
                    Hit::Page(page) => {
                        self.page = page;
                        self.scrolled = 0;
                    }
                    Hit::Choice(setting, choice) => {
                        let change = self.appearance[setting].choices[choice].change.clone();
                        bus.ask(&ToHost::SettingsSet(change));
                    }
                    hit => self.press_on_keys(hit, bus),
                }
            }
            _ => return false,
        }
        true
    }

    fn key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        self.recording_key(key, bus)
    }

    fn scroll(&mut self, lines: i32) -> bool {
        let scrolled = (self.scrolled + lines * self.row_height).clamp(0, self.reach);
        std::mem::replace(&mut self.scrolled, scrolled) != scrolled
    }

    fn title(&self) -> Option<String> {
        Some("Settings".into())
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let (palette, scale, font) = (context.palette, context.scale, context.font);
        let size = (15.0 * scale).round();
        let line_metrics = font.line_metrics(size);
        let row_height = ((line_metrics.ascent - line_metrics.descent) * 1.5).ceil() as i32;
        let measures = Measures {
            font,
            palette,
            scale,
            size,
            small: (12.0 * scale).round(),
            row_height,
            baseline: centred_baseline(font, size, row_height),
            padding: (20.0 * scale).round() as i32,
            gap: (5.0 * scale).round() as i32,
        };
        canvas.fill(palette.background);
        self.hits.clear();
        self.sliders.clear();
        self.row_height = row_height;
        self.tabs_height = row_height * 3 / 2;
        let Some(current) = self.current.clone() else {
            let padding = measures.padding;
            canvas.text(font, size, padding, padding + measures.baseline, palette.dim, "…");
            self.scroll_bar.hide();
            return;
        };
        let top = self.tabs_height + measures.padding / 2 - self.scrolled;
        let end = match self.page {
            Page::Appearance => self.draw_appearance(canvas, &measures, &current, top),
            Page::Keys => self.draw_keys(canvas, &measures, top),
        };
        self.reach = (end + self.scrolled + measures.padding / 2 - canvas.height as i32).max(0);
        // Scrolled further than this size allows: again, from its end.
        if self.scrolled > self.reach {
            self.scrolled = self.reach;
            self.draw(canvas, context);
            return;
        }
        self.draw_tabs(canvas, &measures);
        let (height, room) = (canvas.height as i32, measures.pixels(10.0));
        let below = height - self.tabs_height;
        let bar = ScrollBar {
            strip: (canvas.width as i32 - room, self.tabs_height, room, below),
            total: (below + self.reach) as usize,
            visible: below as usize,
            first: self.scrolled as usize,
            horizontal: false,
        };
        self.scroll_bar.paint(canvas, bar, palette);
    }
}

fn main() -> anyhow::Result<()> {
    let mut panel = SettingsPanel {
        page: Page::Appearance,
        appearance: appearance::settings(),
        current: None,
        hovered: None,
        hits: Vec::new(),
        tabs_height: 0,
        sliders: Vec::new(),
        dragging: None,
        recording: None,
        scrolled: 0,
        reach: 0,
        row_height: 1,
        scroll_bar: ScrollBarPointer::default(),
    };
    panel_toolkit::run(&mut panel)
}

#[cfg(test)]
mod tests;
