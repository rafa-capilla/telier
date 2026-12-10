//! The downloads at the bottom of the pane: painting them, and the pointer
//! on them.

use super::{Held, Web};
use crate::launching::open_outside;
use panel_toolkit::{DrawContext, MouseAction, MouseButton, MouseInput};
use pixel_canvas::{fit_text, Canvas, LineMetrics};
use web_core::downloads::{Download, Progress};
use web_toolbar::icons;

/// Where the rows are, as of the last draw.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rows {
    top: i32,
    height: i32,
    width: i32,
    count: usize,
}

impl Rows {
    /// For `count` rows at the bottom of a pane, under its bars.
    fn at_the_bottom(size: (i32, i32), height: i32, count: usize, bars: i32) -> Self {
        let room = ((size.1 - bars).max(0) / height.max(1)) as usize;
        let count = count.min(room);
        Self { top: size.1 - height * count as i32, height, width: size.0, count }
    }

    /// The row at a point, and whether it is on what closes it.
    fn hit(&self, x: f64, y: f64) -> Option<(usize, bool)> {
        let below = y - f64::from(self.top);
        if below < 0.0 || self.height <= 0 || x < 0.0 || x >= f64::from(self.width) {
            return None;
        }
        let row = (below / f64::from(self.height)) as usize;
        (row < self.count).then_some((row, x >= f64::from(self.width - self.height)))
    }
}

impl Web {
    /// Paints `downloads` over the page. Returns where.
    pub(super) fn paint_downloads(
        canvas: &mut Canvas,
        context: &DrawContext,
        downloads: &[Download],
        bars: i32,
    ) -> Rows {
        let palette = context.palette;
        let size = (14.0 * context.scale).round();
        let metrics = LineMetrics::measure(context.font, size);
        let padding = (10.0 * context.scale).round() as i32;
        let side = (12.0 * context.scale).round() as i32;
        let pane = (canvas.width as i32, canvas.height as i32);
        let rows = Rows::at_the_bottom(pane, metrics.line_height + padding, downloads.len(), bars);
        for (index, download) in downloads.iter().take(rows.count).enumerate() {
            let y = rows.top + index as i32 * rows.height;
            canvas.rect(0, y, rows.width, rows.height, palette.surface);
            if let Progress::Going { received, total: total @ 1.. } = download.progress {
                let done = (received.min(total) as f64 / total as f64 * f64::from(rows.width)) as i32;
                let line = (2.0 * context.scale).round().max(1.0) as i32;
                canvas.rect(0, y + rows.height - line, done, line, palette.focus);
            }
            let shown = fit_text(context.font, size, &download.label(), rows.width - rows.height - padding);
            let baseline = y + padding / 2 + metrics.ascent;
            canvas.text(context.font, size, padding, baseline, palette.foreground, &shown);
            let edge = (rows.height - side) / 2;
            icons::draw(canvas, icons::STOP, (rows.width - rows.height + edge, y + edge), side, palette.dim);
        }
        rows
    }

    /// The pointer on the downloads, or held since it was. Returns whether
    /// it was theirs.
    pub(super) fn mouse_on_downloads(&mut self, mouse: &MouseInput) -> bool {
        let shown: Vec<Download> = self.view().downloads.shown().to_vec();
        let under = self.download_rows.hit(mouse.x, mouse.y).filter(|(row, _)| *row < shown.len());
        let is_theirs = match self.held {
            Some(held) => held == Held::Download,
            None => under.is_some(),
        };
        if !is_theirs {
            return false;
        }
        match mouse.action {
            MouseAction::Press => self.held = Some(Held::Download),
            MouseAction::Release if mouse.button == Some(MouseButton::Left) => {
                self.held = None;
                let Some((row, closes)) = under else { return true };
                match (&shown[row].progress, closes, &self.pages) {
                    (_, true, Some(pages)) => pages.dismiss_download(&shown[row].id),
                    (Progress::Saved(path), false, _) => {
                        // Its folder and not the file: opening it is asked elsewhere.
                        let folder = path.parent().unwrap_or(path).to_string_lossy().into_owned();
                        if let Err(error) = open_outside(&folder) {
                            self.view().notice = Some(format!("cannot open its folder: {error}"));
                        }
                    }
                    _ => {}
                }
            }
            MouseAction::Release => self.held = None,
            MouseAction::Move => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_under_a_point() {
        let rows = Rows::at_the_bottom((400, 300), 20, 2, 36);
        assert_eq!([rows.hit(10.0, 259.0), rows.hit(10.0, 260.0)], [None, Some((0, false))]);
        assert_eq!([rows.hit(385.0, 299.0), rows.hit(10.0, 300.0)], [Some((1, true)), None]);
        assert_eq!(rows.hit(400.0, 270.0), None);
    }

    #[test]
    fn they_do_not_cover_the_bars() {
        assert_eq!(Rows::at_the_bottom((400, 70), 20, 3, 36).count, 1);
        assert_eq!(Rows::at_the_bottom((400, 10), 20, 3, 36).count, 0);
        assert_eq!(Rows::default().hit(0.0, 0.0), None);
    }
}
