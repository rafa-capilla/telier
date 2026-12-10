//! Painting the pane: its bars, the page, what is suggested and what is
//! asked.

use super::{tabs, Web};
use crate::engine::{Install, Tab};
use panel_toolkit::DrawContext;
use pixel_canvas::{centred_baseline, fit_text, Canvas, LineMetrics};
use std::collections::HashMap;

use web_core::address::Address;
use web_toolbar::bar::{draw_field, Content, Place};

impl Web {
    /// What is said when there is no page to see.
    fn explanation(view: &Tab) -> Option<String> {
        if let Some(problem) = &view.problem {
            return Some(problem.clone());
        }
        match (&view.current, view.opening) {
            (None, true) => Some("Opening…".into()),
            (None, false) => Some("Type an address".into()),
            _ => None,
        }
    }

    pub(super) fn paint(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let palette = context.palette;
        let size = (14.0 * context.scale).round();
        let metrics = LineMetrics::measure(context.font, size);
        let padding = (10.0 * context.scale).round() as i32;
        let row_height = metrics.line_height + padding;
        let width = canvas.width as i32;
        let height = self.bar.bottom();
        if self.advances.0 != context.scale {
            self.advances = (context.scale, HashMap::new());
        }
        if let Some(field) = &self.typing {
            let size = self.bar.text_size();
            for character in field.text().chars().chain([' ']) {
                self.advances.1.entry(character).or_insert_with(|| context.font.character_advance(character, size));
            }
        }
        let all = self.view.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let view = all.front();

        canvas.fill(palette.background);
        let message = Self::explanation(view);
        let page_start = (height as usize * canvas.width as usize).min(canvas.pixels.len());
        if message.is_none() {
            view.frame.copy_to(&mut canvas.pixels[page_start..], canvas.width as usize);
        }
        if let Some(text) = message.as_ref().filter(|_| view.problem.is_none()) {
            let shown = fit_text(context.font, size, text, width - 2 * padding);
            let length = Canvas::text_width(context.font, size, &shown);
            let (x, room) = ((width - length) / 2, canvas.height as i32 - height);
            let baseline = height + centred_baseline(context.font, size, room);
            canvas.text(context.font, size, x, baseline, palette.dim, &shown);
        }
        let content = Content {
            url: &view.url,
            field: self.typing.as_ref(),
            can_go_back: view.history.can_go_back(),
            can_go_forward: view.history.can_go_forward(),
            loading: view.loading,
            can_go_outside: matches!(Address::of_url(&view.url), Ok(Address::Web(_))),
            hovered: self.hovered,
        };
        self.download_rows = Self::paint_downloads(canvas, context, all.downloads.shown(), height);
        let (install_buttons, install_height) = Self::paint_install(canvas, context, &all, height, self.pointed);
        self.install_buttons = install_buttons;
        self.bar.draw(canvas, context, &content);
        let labels: Vec<String> = all.tabs().iter().map(tabs::label).collect();
        self.tab_bar.draw(canvas, context, &labels, self.hovered_tab);
        if self.typing.is_some() && view.dialog.is_none() {
            for (index, place) in self.suggestions.places.iter().enumerate() {
                let y = height + index as i32 * row_height;
                let chosen = self.suggestions.chosen == Some(index);
                canvas.rect(0, y, width, row_height, if chosen { palette.selected } else { palette.surface });
                let baseline = y + padding / 2 + metrics.ascent;
                let url = fit_text(context.font, size, &place.url, (width - 3 * padding) / 2);
                let title = fit_text(context.font, size, &place.title, (width - 3 * padding) / 2);
                canvas.text(context.font, size, padding, baseline, palette.foreground, &url);
                canvas.text(context.font, size, width / 2 + padding / 2, baseline, palette.dim, &title);
            }
            self.suggestions.row_height = row_height;
            if !self.suggestions.places.is_empty() {
                return;
            }
        }
        let mut row = |y: i32, color: u32, text: &str| {
            canvas.rect(0, y, width, row_height, palette.surface);
            let shown = fit_text(context.font, size, text, width - 2 * padding);
            canvas.text(context.font, size, padding, y + padding / 2 + metrics.ascent, color, &shown);
        };
        let mut top = height + install_height;
        // What is said in place of the page is said once.
        let has_screen = view.current.is_none() && all.engine.install != Install::None;
        let problem = if has_screen { &None } else { &view.problem };
        for text in [&self.mistake, &all.notice, problem].into_iter().flatten() {
            row(top, palette.foreground, text);
            top += row_height;
        }
        if let Some(dialog) = &view.dialog {
            let choices = match (&self.prompt, dialog.is_question) {
                (Some(_), _) => "Enter: accept · Escape: cancel",
                (None, true) => "Enter: yes · Escape: no",
                (None, false) => "Enter: close",
            };
            row(top, palette.foreground, &dialog.message.replace('\n', " "));
            top += row_height;
            if self.prompt.is_some() {
                row(top, palette.foreground, "");
                let height = row_height - padding / 2;
                self.prompt_place = Place { x: padding, y: top, width: width - 2 * padding, height };
                top += row_height;
            }
            row(top, palette.dim, choices);
            if let Some((_, field)) = &self.prompt {
                draw_field(canvas, context, self.prompt_place, field);
            }
        }
        let on_page = self.pointed.1 >= f64::from(height);
        if on_page
            && self.held.is_none()
            && self.page_menu.is_none()
            && view.dialog.is_none()
            && !view.tooltip.is_empty()
        {
            let text = view.tooltip.split_whitespace().collect::<Vec<_>>().join(" ");
            let shown = fit_text(context.font, size, &text, width - 2 * padding);
            let box_width = Canvas::text_width(context.font, size, &shown) + 2 * padding;
            let x = (self.pointed.0 as i32).min(width - box_width).max(0);
            // Under the pointer; over it, if there is no room.
            let below = self.pointed.1 as i32 + 2 * padding;
            let y = if below + row_height <= canvas.height as i32 { below } else { below - 3 * padding - row_height };
            canvas.rect(x, y, box_width, row_height, palette.selected);
            let baseline = y + padding / 2 + metrics.ascent;
            canvas.text(context.font, size, x + padding, baseline, palette.foreground, &shown);
        }
        if let Some(open) = &self.page_menu {
            open.menu.draw(canvas, context);
        }
        if self.held.is_none() && self.typing.is_none() {
            if let Some((part, hint)) = self.hovered.and_then(|part| Some((part, part.hint(view.loading)?))) {
                let shown = fit_text(context.font, size, hint, width - 2 * padding);
                let box_width = Canvas::text_width(context.font, size, &shown) + 2 * padding;
                let x = self.bar.place(part).x.min(width - box_width).max(0);
                canvas.rect(x, height, box_width, row_height, palette.selected);
                let baseline = height + padding / 2 + metrics.ascent;
                canvas.text(context.font, size, x + padding, baseline, palette.foreground, &shown);
            }
        }
    }
}
