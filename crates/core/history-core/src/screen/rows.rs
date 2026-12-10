//! Painting the commits: their place in the graph, their references, what
//! they say, who wrote them and when.

use super::paint::{reference_color, Style};
use super::{Screen, Writing};
use crate::lanes::{PlacedRow, Segment, Span, Style as LineStyle};
use crate::model::{Commit, Reference, ReferenceKind};
use crate::session::{Row, LANES_KEPT};
use color_theme::Palette;
use pixel_canvas::{blend, vertical_curve, Canvas, Point};

/// The graph takes at most this part of the width.
const GRAPH_PART: f32 = 0.35;

/// Where the parts of a row are across.
struct Columns {
    graph: i32,
    lane_width: i32,
    /// The lanes that fit.
    lanes: u16,
    text: i32,
    author: i32,
    date: i32,
    right: i32,
}

impl Screen {
    pub(super) fn paint_rows(&mut self, canvas: &mut Canvas, style: &Style) {
        let sight = self.top..(self.top + self.layout.page).min(self.session.row_count());
        self.session.need(sight.end);
        let columns = self.columns(style, sight.clone());
        for index in sight {
            let y = self.layout.top + (index - self.top) as i32 * style.row_height;
            self.paint_row(canvas, index, y, &columns, style);
        }
        if self.session.row_count() == 0 && self.session.error().is_none() {
            let is_reading = self.session.is_waiting() || self.session.graph().has_more();
            let text = if is_reading { "reading the history…" } else { "no commits" };
            style.text(
                canvas,
                (columns.graph, self.layout.top),
                columns.right - columns.graph,
                style.palette.dim,
                text,
            );
        }
    }

    fn columns(&self, style: &Style, sight: std::ops::Range<usize>) -> Columns {
        let padding = style.pixels(8.0);
        let graph = self.layout.branches + padding;
        let right = self.layout.width - padding;
        let width = (right - graph).max(1);
        let lane_width = style.pixels(14.0);
        let fit = ((width as f32 * GRAPH_PART) as i32 / lane_width).clamp(1, i32::from(LANES_KEPT)) as u16;
        let used = sight.filter_map(|index| self.session.placed(index)).map(widest_lane).max().unwrap_or(0) + 1;
        let lanes = used.min(fit);
        let date_width = style.width("0000-00-00 00:00");
        let (has_date, has_author) = (width > style.pixels(420.0), width > style.pixels(560.0));
        let date = if has_date { right - date_width } else { right + padding };
        let author = if has_author { date - padding - style.pixels(130.0) } else { date };
        let text = graph + i32::from(lanes) * lane_width + padding;
        Columns { graph, lane_width, lanes, text, author, date, right }
    }

    fn paint_row(&self, canvas: &mut Canvas, index: usize, y: i32, columns: &Columns, style: &Style) {
        let palette = style.palette;
        if self.session.selected_index() == Some(index) {
            let is_focused = style.focused && self.writing == Writing::Commits;
            let left = self.layout.branches;
            let color = if is_focused { palette.selected } else { palette.surface };
            canvas.rect(left, y, self.layout.width - left, style.row_height, color);
            if is_focused {
                canvas.rect(left, y, style.pixels(3.0), style.row_height, palette.focus);
            }
        }
        let padding = style.pixels(8.0);
        match self.session.row(index) {
            Some(Row::Changes(count)) => {
                paint_node(canvas, columns, y, (0, palette.dim, true), style);
                let files = if count == 1 { "1 file".into() } else { format!("{count} files") };
                let text = format!("Changes without a commit: {files}");
                style.text(canvas, (columns.text, y), columns.right - columns.text, palette.foreground, &text);
            }
            Some(Row::Commit { commit, visible }) => {
                if let Some(placed) = self.session.placed(index) {
                    let is_hollow = commit.parents.len() > 1;
                    paint_place(canvas, placed, y, columns, is_hollow, style);
                }
                let end = columns.author - padding;
                let mut x = columns.text + self.paint_references(canvas, commit, (columns.text, y), end, style);
                if visible.folded > 0 {
                    let hidden = format!("[+{}] ", visible.folded);
                    x += style.text(canvas, (x, y), end - x, palette.accent, &hidden);
                }
                style.text(canvas, (x, y), end - x, palette.foreground, &commit.subject);
                let author_room = columns.date - columns.author - padding;
                style.text(canvas, (columns.author, y), author_room, palette.dim, &commit.author.name);
                style.text(canvas, (columns.date, y), columns.right - columns.date, palette.dim, &commit.author.date);
            }
            None => {}
        }
    }

    /// Returns the width they take.
    fn paint_references(
        &self,
        canvas: &mut Canvas,
        commit: &Commit,
        (x, y): (i32, i32),
        end: i32,
        style: &Style,
    ) -> i32 {
        let here: Vec<&Reference> =
            self.session.references().iter().filter(|reference| reference.target == commit.id).collect();
        let is_on_branch = here.iter().any(|reference| reference.is_current);
        // At most half the room, so that the subject is also seen.
        let limit = x + (end - x) / 2;
        let padding = style.pixels(5.0);
        let mut at = x;
        for reference in here {
            // The branch checked out already says it.
            if reference.kind == ReferenceKind::Head && is_on_branch {
                continue;
            }
            let room = limit - at - 2 * padding;
            if room < style.pixels(20.0) {
                break;
            }
            let color = reference_color(reference.kind, style.palette);
            let width = style.width(&reference.label).min(room);
            let gap = style.pixels(3.0);
            let fill = blend(style.palette.background, color, if reference.is_current { 90 } else { 40 });
            canvas.rect(at, y + gap, width + 2 * padding, style.row_height - 2 * gap, fill);
            style.text(canvas, (at + padding, y), room, color, &reference.label);
            at += width + 3 * padding;
        }
        at - x
    }
}

/// The last lane of a row there is something in.
fn widest_lane(row: &PlacedRow) -> u16 {
    let lanes = row.segments.iter().map(|segment| match segment.span {
        Span::Through(from, to) => from.max(to),
        Span::ToNode(lane) | Span::FromNode(lane) => lane,
    });
    lanes.max().unwrap_or(0).max(row.lane)
}

fn group_color(group: u32, palette: &Palette) -> u32 {
    // Without black, white and grey: they are not told from the rest.
    const COLORS: [usize; 6] = [4, 2, 5, 3, 6, 1];
    palette.ansi[COLORS[group as usize % COLORS.len()]]
}

fn lane_x(lane: u16, columns: &Columns) -> f32 {
    columns.graph as f32 + (f32::from(lane) + 0.5) * columns.lane_width as f32
}

fn paint_place(canvas: &mut Canvas, row: &PlacedRow, y: i32, columns: &Columns, is_hollow: bool, style: &Style) {
    for segment in &row.segments {
        paint_segment(canvas, row.lane, segment, y, columns, style);
    }
    if row.lane < columns.lanes {
        paint_node(canvas, columns, y, (row.lane, group_color(row.group, style.palette), is_hollow), style);
    }
}

fn paint_segment(canvas: &mut Canvas, node: u16, segment: &Segment, y: i32, columns: &Columns, style: &Style) {
    let (top, bottom) = (y as f32, (y + style.row_height) as f32);
    let middle = (top + bottom) / 2.0;
    let ((from, start), (to, end)) = match segment.span {
        Span::Through(from, to) => ((from, top), (to, bottom)),
        Span::ToNode(from) => ((from, top), (node, middle)),
        Span::FromNode(to) => ((node, middle), (to, bottom)),
    };
    // Those that do not fit are left out whole, and so nothing is painted
    // over the text.
    if from >= columns.lanes || to >= columns.lanes {
        return;
    }
    let (start, end) = ((lane_x(from, columns), start), (lane_x(to, columns), end));
    let color = group_color(segment.group, style.palette);
    let width = 1.6 * style.scale;
    let points = if from == to { vec![start, end] } else { vertical_curve(start, end) };
    match segment.style {
        LineStyle::Direct => canvas.stroke(&points, width, color),
        LineStyle::Ancestor => {
            dashes(&points, 2.5 * style.scale).into_iter().for_each(|dash| canvas.stroke(&dash, width, color))
        }
        LineStyle::Cut => {
            canvas.stroke(&points, width, color);
            let reach = 3.0 * style.scale;
            let arrow = [(end.0 - reach, end.1 - reach), (end.0, end.1 - 1.0), (end.0 + reach, end.1 - reach)];
            canvas.stroke(&arrow, width, color);
        }
    }
}

/// The line through `points` in pieces, with gaps as long as them.
fn dashes(points: &[Point], length: f32) -> Vec<[Point; 2]> {
    let mut pieces = Vec::new();
    let mut walked = 0.0_f32;
    for ends in points.windows(2) {
        let ((start_x, start_y), (end_x, end_y)) = (ends[0], ends[1]);
        let whole = (end_x - start_x).hypot(end_y - start_y);
        let at = |part: f32| (start_x + (end_x - start_x) * part / whole, start_y + (end_y - start_y) * part / whole);
        let mut done = 0.0;
        while done < whole {
            let step = (length - walked % length).max(0.1).min(whole - done);
            if ((walked / length) as u32).is_multiple_of(2) {
                pieces.push([at(done), at(done + step)]);
            }
            done += step;
            walked += step;
        }
    }
    pieces
}

/// The node of a lane: its colour, and whether only its edge is painted.
fn paint_node(
    canvas: &mut Canvas,
    columns: &Columns,
    y: i32,
    (lane, color, is_hollow): (u16, u32, bool),
    style: &Style,
) {
    let centre = (lane_x(lane, columns), y as f32 + style.row_height as f32 / 2.0);
    let radius = 4.0 * style.scale;
    canvas.disc(centre, radius, color);
    if is_hollow {
        canvas.disc(centre, radius - 1.6 * style.scale, style.palette.background);
    }
}
