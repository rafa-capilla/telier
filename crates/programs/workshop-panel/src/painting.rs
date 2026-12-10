//! Drawing the workshop, from where [`Gallery`] puts everything.

use crate::gallery::{Area, Card, Gallery, Home, Section, Target};
use crate::row_menu::draw_dots;
use panel_toolkit::{DrawContext, IconLines, PanePreview, SavedChoice};
use pixel_canvas::{blend, centred_baseline, fit_text, Canvas, Point};
use std::collections::BTreeMap;

/// The square the drawings of the kinds are made in, and their lines.
const ICON_SIDE: f32 = 24.0;
const ICON_STROKE: f32 = 1.6;

/// A workspace being dragged.
pub struct Dragged {
    pub card: (usize, usize),
    pub at: (f64, f64),
    /// Where it would go.
    pub drop: Option<Home>,
}

pub struct Shown<'a> {
    pub saved: &'a [SavedChoice],
    pub icons: &'a BTreeMap<String, IconLines>,
    pub gallery: &'a Gallery,
    pub dragged: Option<Dragged>,
    pub hovered: Option<Target>,
    pub scrolled: i32,
    /// The folder being typed.
    pub folder: Option<&'a str>,
    pub error: Option<&'a str>,
}

fn counted(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// The line of the sides of `area`, inside it.
pub fn outline(canvas: &mut Canvas, area: Area, thickness: i32, color: u32) {
    let Area { x, y, width, height } = area;
    canvas.rect(x, y, width, thickness, color);
    canvas.rect(x, y + height - thickness, width, thickness, color);
    canvas.rect(x, y, thickness, height, color);
    canvas.rect(x + width - thickness, y, thickness, height, color);
}

/// Colours what is in `area`.
pub fn tint(canvas: &mut Canvas, area: Area, color: u32, alpha: u32) {
    let (width, height) = (canvas.width as i32, canvas.height as i32);
    let (left, right) = (area.x.clamp(0, width), (area.x + area.width).clamp(0, width));
    for row in area.y.clamp(0, height)..(area.y + area.height).clamp(0, height) {
        let start = (row * width) as usize;
        let pixels = &mut canvas.pixels[start + left as usize..start + right as usize];
        pixels.iter_mut().for_each(|pixel| *pixel = blend(*pixel, color, alpha));
    }
}

/// A button, with the colour of its border.
pub fn button(canvas: &mut Canvas, context: &DrawContext, area: Area, label: &str, border: u32) {
    let DrawContext { palette, font, scale, .. } = *context;
    let size = (13.0 * scale).round();
    canvas.rect(area.x, area.y, area.width, area.height, blend(palette.surface, border, 30));
    outline(canvas, area, scale.round().max(1.0) as i32, border);
    let label = fit_text(font, size, label, area.width - (12.0 * scale).round() as i32);
    let x = area.x + (area.width - Canvas::text_width(font, size, &label)) / 2;
    canvas.text(font, size, x, area.y + centred_baseline(font, size, area.height), palette.foreground, &label);
}

/// Where a pane goes in a thumbnail.
fn pane_area(pane: &PanePreview, inside: Area) -> Area {
    let along = |start: i32, length: i32, part: f64| start + (f64::from(length) * part.clamp(0.0, 1.0)).round() as i32;
    let (x, y) = (along(inside.x, inside.width, pane.left), along(inside.y, inside.height, pane.top));
    let (right, bottom) = (along(inside.x, inside.width, pane.right), along(inside.y, inside.height, pane.bottom));
    Area { x, y, width: right - x, height: bottom - y }
}

impl Shown<'_> {
    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext) {
        canvas.fill(context.palette.background);
        for section in &self.gallery.sections {
            self.section(canvas, context, section);
        }
        // Over the line of the first project: that of a group stands out.
        for title in &self.gallery.titles {
            let DrawContext { palette, font, scale, .. } = *context;
            let baseline = title.area.y + (28.0 * scale).round() as i32 - self.scrolled;
            canvas.text(font, (18.0 * scale).round(), title.area.x, baseline, palette.foreground, title.text);
            let line = title.area.y + title.area.height - self.scrolled;
            let thickness = (2.0 * scale).round().max(2.0) as i32;
            canvas.rect(title.area.x, line, title.area.width, thickness, blend(palette.line, palette.dim, 110));
        }
        for card in &self.gallery.cards {
            self.card(canvas, context, card);
        }
        for (entry, area) in self.gallery.dots() {
            let is_hovered = self.hovered == Some(Target::Dots(*entry));
            let color = if is_hovered { context.palette.accent } else { context.palette.dim };
            let (x, y) = (area.x + area.width - area.width / 4, area.y + area.height / 2 - self.scrolled);
            draw_dots(canvas, x, y, context.scale, color);
        }
        self.new_buttons(canvas, context);
        if let Some(home) = self.dragged.as_ref().and_then(|dragged| dragged.drop) {
            self.drop_place(canvas, context, home);
        }
        self.header(canvas, context);
        if let Some(dragged) = &self.dragged {
            self.under_pointer(canvas, context, dragged);
        }
        if let Some(error) = self.error {
            let DrawContext { palette, font, scale, .. } = *context;
            let (size, height) = ((12.0 * scale).round(), (32.0 * scale).round() as i32);
            let top = canvas.height as i32 - height;
            canvas.rect(0, top, canvas.width as i32, height, palette.surface);
            let text = fit_text(font, size, error, canvas.width as i32 - 2 * self.gallery.margin);
            let baseline = top + centred_baseline(font, size, height);
            canvas.text(font, size, self.gallery.margin, baseline, palette.error, &text);
        }
    }

    fn header(&self, canvas: &mut Canvas, context: &DrawContext) {
        let DrawContext { palette, font, scale, .. } = *context;
        let gallery = self.gallery;
        let pixels = |length: f32| (length * scale).round() as i32;
        canvas.rect(0, 0, canvas.width as i32, gallery.header, palette.background);
        let canvas_width = canvas.width as i32;
        let (left, small) = (gallery.margin, (12.0 * scale).round());
        let centred = |size, text: &str| (canvas_width - Canvas::text_width(font, size, text)) / 2;
        let (name, name_size) = ("Telier", (28.0 * scale).round());
        let name_baseline = pixels(48.0) + centred_baseline(font, name_size, pixels(28.0));
        canvas.text(font, name_size, centred(name_size, name), name_baseline, palette.foreground, name);
        let right = canvas_width - left;
        let (text, ink) = match self.folder {
            Some(folder) => (format!("Folder: {folder}▏"), palette.accent),
            None => ("What are you working on?".to_string(), palette.dim),
        };
        // Of a folder that does not fit, its end is what is being typed.
        let mut shown = text.as_str();
        while self.folder.is_some() && !shown.is_empty() && Canvas::text_width(font, small, shown) > right - left {
            shown = &shown[shown.chars().next().map_or(0, char::len_utf8)..];
        }
        let shown = fit_text(font, small, shown, right - left);
        canvas.text(font, small, centred(small, &shown), pixels(98.0), ink, &shown);
    }

    fn section(&self, canvas: &mut Canvas, context: &DrawContext, section: &Section) {
        let DrawContext { palette, font, scale, .. } = *context;
        let pixels = |length: f32| (length * scale).round() as i32;
        let Area { x, y, width, .. } = section.heading;
        let y = y - self.scrolled;
        let hairline = blend(palette.background, palette.line, 150);
        let margin = self.gallery.margin;
        canvas.rect(margin, section.top - self.scrolled, canvas.width as i32 - 2 * margin, 1, hairline);
        let is_hovered = self.hovered == Some(Target::Entry(section.entry));
        let ink = if is_hovered { palette.accent } else { palette.foreground };
        let project = &self.saved[section.entry];
        let title = &project.choice.name;
        let (size, small) = ((16.0 * scale).round(), (12.0 * scale).round());
        canvas.text(font, size, x, y + pixels(15.0), ink, &fit_text(font, size, title, width));
        let count = counted(project.workspaces.len(), "workspace");
        let folder = project.folder.as_deref().unwrap_or("");
        canvas.text(font, small, x, y + pixels(34.0), palette.dim, &fit_text(font, small, folder, width));
        if !self.gallery.is_narrow {
            canvas.text(font, small, x, y + pixels(53.0), palette.dim, &fit_text(font, small, &count, width));
        }
    }

    /// What makes one of a group, at the right of its title.
    fn new_buttons(&self, canvas: &mut Canvas, context: &DrawContext) {
        let gallery = self.gallery;
        let buttons =
            [(gallery.folder, Target::Folder, "+ New project"), (gallery.new, Target::New, "+ New workspace")];
        for (area, target, label) in buttons {
            let is_hovered = self.hovered == Some(target);
            let border = if is_hovered { context.palette.accent } else { context.palette.line };
            button(canvas, context, Area { y: area.y - self.scrolled, ..area }, label, border);
        }
    }

    /// Where what is dragged would go, as where a pane would.
    fn drop_place(&self, canvas: &mut Canvas, context: &DrawContext, home: Home) {
        let Some(area) = self.gallery.area_of(home) else { return };
        let grown = (8.0 * context.scale).round() as i32;
        let area =
            Area { x: area.x - grown, y: area.y - self.scrolled, width: area.width + 2 * grown, height: area.height };
        tint(canvas, area, context.palette.drop_preview, 40);
        outline(canvas, area, (2.0 * context.scale).round().max(1.0) as i32, context.palette.drop_preview);
    }

    /// The workspace dragged, by the pointer.
    fn under_pointer(&self, canvas: &mut Canvas, context: &DrawContext, dragged: &Dragged) {
        let workspace = self.saved.get(dragged.card.0).and_then(|saved| saved.workspaces.get(dragged.card.1));
        let Some(workspace) = workspace else { return };
        let pixels = |length: f32| (length * context.scale).round() as i32;
        let (x, y) = (dragged.at.0 as i32 + pixels(10.0), dragged.at.1 as i32 + pixels(10.0));
        let area = Area { x, y, width: pixels(120.0), height: pixels(70.0) };
        self.thumbnail(canvas, context, area, &workspace.panes, true);
    }

    /// A workspace: its thumbnail and its caption.
    fn card(&self, canvas: &mut Canvas, context: &DrawContext, card: &Card) {
        let DrawContext { palette, font, scale, .. } = *context;
        let pixels = |length: f32| (length * scale).round() as i32;
        let is_hovered = self.hovered == Some(Target::Card(card.entry, card.workspace));
        let saved = &self.saved[card.entry];
        let workspace = saved.workspaces.get(card.workspace);
        let panes = workspace.map_or(&[][..], |workspace| &workspace.panes);
        let inside = Area { y: card.thumbnail.y - self.scrolled, ..card.thumbnail };
        self.thumbnail(canvas, context, inside, panes, is_hovered);
        if self.dragged.as_ref().is_some_and(|dragged| dragged.card == (card.entry, card.workspace)) {
            tint(canvas, inside, palette.background, 150);
        }

        let is_of_project = matches!(card.home, Some(Home::Project(_)));
        let name_size: f32 = if is_of_project { 13.0 } else { 16.0 };
        let (size, small) = ((name_size * scale).round(), (11.0 * scale).round());
        let caption = Area { y: card.caption.y - self.scrolled, ..card.caption };
        let baseline = caption.y + pixels(18.0);
        let left = caption.x;
        let count = match workspace {
            Some(workspace) => counted(workspace.panes.len(), "pane"),
            None => String::new(),
        };
        let count_left = caption.x + caption.width - Canvas::text_width(font, small, &count);
        canvas.text(font, small, count_left, baseline, palette.dim, &count);
        // What is not of a project goes by the name of its file, which opens it.
        let name = match workspace {
            Some(workspace) if is_of_project => &workspace.name,
            _ => &saved.choice.name,
        };
        let name = fit_text(font, size, name, count_left - left - pixels(8.0));
        canvas.text(font, size, left, baseline, palette.foreground, &name);
        if let Some(folder) = saved.folder.as_deref().filter(|_| !is_of_project) {
            let folder = fit_text(font, small, folder, caption.width);
            canvas.text(font, small, left, baseline + pixels(17.0), palette.dim, &folder);
        }
    }

    /// One flat surface, with a hairline between the panes and the drawing
    /// of the kind of each.
    fn thumbnail(&self, canvas: &mut Canvas, context: &DrawContext, inside: Area, panes: &[PanePreview], is_lit: bool) {
        let DrawContext { palette, scale, .. } = *context;
        let pixels = |length: f32| (length * scale).round() as i32;
        let surface = if is_lit { blend(palette.surface, palette.accent, 28) } else { palette.surface };
        let hairline = blend(surface, palette.line, 190);
        let line = pixels(1.0).max(1);
        canvas.rect(inside.x, inside.y, inside.width, inside.height, surface);
        for pane in panes {
            let area = pane_area(pane, inside);
            canvas.rect(area.x, area.y, line, area.height, hairline);
            canvas.rect(area.x, area.y, area.width, line, hairline);
            let side = (area.width.min(area.height) - pixels(8.0)).min(pixels(18.0));
            if let Some(icon) = self.icons.get(&pane.kind).filter(|_| side >= pixels(9.0)) {
                let corner = ((area.x + (area.width - side) / 2) as f32, (area.y + (area.height - side) / 2) as f32);
                let ink = if is_lit { palette.foreground } else { blend(surface, palette.dim, 170) };
                draw_icon(canvas, icon, corner, side as f32, ink);
            }
        }
        outline(canvas, inside, line, if is_lit { palette.accent } else { hairline });
    }
}

fn draw_icon(canvas: &mut Canvas, icon: &IconLines, corner: Point, side: f32, color: u32) {
    let scale = side / ICON_SIDE;
    for line in icon {
        let points: Vec<Point> = line.iter().map(|(x, y)| (corner.0 + x * scale, corner.1 + y * scale)).collect();
        canvas.stroke(&points, (ICON_STROKE * scale).max(1.0), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_fill_the_thumbnail_and_meet() {
        let pane = |left, right| PanePreview { kind: "text".into(), left, top: 0.0, right, bottom: 1.0 };
        let inside = Area { x: 10, y: 20, width: 101, height: 50 };
        let (first, second) = (pane_area(&pane(0.0, 0.333), inside), pane_area(&pane(0.333, 1.0), inside));
        assert_eq!((first.x, first.x + first.width), (10, second.x));
        assert_eq!((second.x + second.width, second.height), (111, 50));
        // What is written by hand out of its place stays inside.
        assert_eq!(pane_area(&pane(-1.0, 7.0), inside), inside);
    }

    #[test]
    fn counts() {
        assert_eq!((counted(1, "pane"), counted(0, "pane")), ("1 pane".to_string(), "0 panes".to_string()));
    }
}
