//! What is said of the engine: that it has to be installed, in place of the
//! page, and that there is a newer one, in a row under the bar.

use super::{Held, Web};
use crate::engine::Install;
use cef_installing::{pinned, Progress};
use panel_toolkit::{DrawContext, KeyInput, MouseAction, MouseButton, MouseInput};
use pixel_canvas::{centred_baseline, fit_text, Canvas, LineMetrics};
use web_toolbar::bar::Place;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Install,
    Stop,
    InstallNewer,
    Dismiss,
}

/// What can be chosen, and where, as of the last draw.
#[derive(Debug, Default)]
pub struct Buttons(Vec<(Choice, Place)>);

impl Buttons {
    fn at(&self, x: f64, y: f64) -> Option<Choice> {
        let inside =
            |value: f64, start: i32, length: i32| value >= f64::from(start) && value < f64::from(start + length);
        let is_there = |place: &Place| inside(x, place.x, place.width) && inside(y, place.y, place.height);
        self.0.iter().find(|(_, place)| is_there(place)).map(|(choice, _)| *choice)
    }
}

/// What is said, and what can be chosen.
#[derive(Debug, Default, PartialEq, Eq)]
struct Said {
    lines: Vec<String>,
    choices: Vec<(Choice, &'static str)>,
}

fn progress_text(progress: Progress) -> String {
    match progress {
        Progress::Downloading { received, total } => {
            format!("Downloading: {} of {} MB", received / 1_000_000, total / 1_000_000)
        }
        Progress::Unpacking => "Unpacking: it takes about a minute".into(),
    }
}

/// In place of the page, while there is nothing to show it with.
fn screen(install: &Install) -> Option<Said> {
    let release = pinned();
    let what = format!("The web panes need Chromium {}, as a library (CEF).", release.chromium());
    let whence =
        format!("{} MB, from cef-builds.spotifycdn.com. It is kept apart, only for telier.", release.megabytes());
    let (lines, choices) = match install {
        Install::Asking => (vec![what, whence], vec![(Choice::Install, "Download")]),
        Install::Elsewhere => (vec![what, "Another pane is downloading it.".into()], vec![]),
        Install::Going(progress) => (vec![what, progress_text(*progress)], vec![(Choice::Stop, "Stop")]),
        Install::Failed(why) => {
            (vec![what, format!("It could not be installed: {why}")], vec![(Choice::Install, "Try again")])
        }
        Install::None | Install::NewerReady | Install::NewerFailed(_) => return None,
    };
    Some(Said { lines, choices })
}

/// Under the bar, while there is a page.
fn row(install: &Install, newer: Option<&cef_installing::Release>) -> Option<Said> {
    let dismiss = (Choice::Dismiss, "Not now");
    let (line, choices) = match (install, newer) {
        (Install::Going(progress), _) => {
            (format!("Chromium: {}", progress_text(*progress)), vec![(Choice::Stop, "Stop")])
        }
        (Install::NewerReady, _) => {
            ("The newer Chromium is used once every web pane is closed".into(), vec![(Choice::Dismiss, "Close")])
        }
        (Install::NewerFailed(why), _) => {
            (format!("The newer Chromium could not be installed: {why}"), vec![(Choice::Dismiss, "Close")])
        }
        (Install::None, Some(release)) => (
            format!("There is a newer Chromium, {} ({} MB)", release.chromium(), release.megabytes()),
            vec![(Choice::InstallNewer, "Download"), dismiss],
        ),
        _ => return None,
    };
    Some(Said { lines: vec![line], choices })
}

impl Web {
    /// Whether it is shown in place of the page.
    pub(super) fn has_install_screen(&self) -> bool {
        let view = self.view();
        view.front().current.is_none() && screen(&view.engine.install).is_some()
    }

    /// Paints it. Returns what can be chosen, and how tall its row is if it
    /// is one.
    pub(super) fn paint_install(
        canvas: &mut Canvas,
        context: &DrawContext,
        view: &crate::engine::View,
        bars: i32,
        pointed: (f64, f64),
    ) -> (Buttons, i32) {
        let palette = context.palette;
        let size = (14.0 * context.scale).round();
        let metrics = LineMetrics::measure(context.font, size);
        let padding = (10.0 * context.scale).round() as i32;
        let height = metrics.line_height + padding;
        let width = canvas.width as i32;
        let mut buttons = Buttons::default();
        let mut button = |canvas: &mut Canvas, choice: Choice, label: &str, x: i32, y: i32| {
            let length = Canvas::text_width(context.font, size, label) + 2 * padding;
            let place = Place { x, y, width: length, height };
            buttons.0.push((choice, place));
            let is_under = Buttons(vec![(choice, place)]).at(pointed.0, pointed.1).is_some();
            canvas.rect(x, y, length, height, if is_under { palette.focus } else { palette.selected });
            let baseline = y + centred_baseline(context.font, size, height);
            let ink = if is_under { palette.background } else { palette.foreground };
            canvas.text(context.font, size, x + padding, baseline, ink, label);
            length
        };
        let said = if view.front().current.is_none() { screen(&view.engine.install) } else { None };
        if let Some(said) = said {
            canvas.rect(0, bars, width, canvas.height as i32 - bars, palette.background);
            let room = canvas.height as i32 - bars;
            let mut top = bars + ((room - 4 * height) / 2).max(0);
            for line in &said.lines {
                let shown = fit_text(context.font, size, line, width - 2 * padding);
                let x = (width - Canvas::text_width(context.font, size, &shown)) / 2;
                let baseline = top + centred_baseline(context.font, size, height);
                canvas.text(context.font, size, x, baseline, palette.foreground, &shown);
                top += height;
            }
            if let Install::Going(Progress::Downloading { received, total }) = view.engine.install {
                let (whole, line) = (width / 2, (3.0 * context.scale).round() as i32);
                let done = (received as f64 / total.max(1) as f64 * f64::from(whole)) as i32;
                canvas.rect((width - whole) / 2, top, whole, line, palette.surface);
                canvas.rect((width - whole) / 2, top, done.min(whole), line, palette.focus);
            }
            for (choice, label) in said.choices {
                let length = Canvas::text_width(context.font, size, label) + 2 * padding;
                button(canvas, choice, label, (width - length) / 2, top + padding);
            }
            return (buttons, 0);
        }
        let Some(said) = row(&view.engine.install, view.engine.newer.as_ref()) else { return (buttons, 0) };
        canvas.rect(0, bars, width, height, palette.surface);
        let mut right = width;
        for (choice, label) in said.choices.into_iter().rev() {
            right -= Canvas::text_width(context.font, size, label) + 2 * padding;
            button(canvas, choice, label, right, bars);
            right -= padding / 2;
        }
        let shown = fit_text(context.font, size, &said.lines[0], (right - 2 * padding).max(0));
        let baseline = bars + centred_baseline(context.font, size, height);
        canvas.text(context.font, size, padding, baseline, palette.foreground, &shown);
        (buttons, height)
    }

    /// The pointer on it, or held since it was. Returns whether it was its.
    pub(super) fn mouse_on_install(&mut self, mouse: &MouseInput) -> bool {
        let under = self.install_buttons.at(mouse.x, mouse.y);
        let is_its = match self.held {
            Some(held) => matches!(held, Held::Install(_)),
            None => under.is_some(),
        };
        if !is_its {
            return false;
        }
        match mouse.action {
            MouseAction::Press => {
                self.held = Some(Held::Install(under.filter(|_| mouse.button == Some(MouseButton::Left))));
            }
            MouseAction::Release => {
                if let Some(Held::Install(Some(pressed))) = self.held.take() {
                    if under == Some(pressed) {
                        self.choose_of_install(pressed);
                    }
                }
            }
            MouseAction::Move => {}
        }
        true
    }

    /// Enter chooses what there is in place of the page. Returns whether it
    /// was that.
    pub(super) fn install_key(&mut self, key: &KeyInput) -> bool {
        if key.key.as_deref() != Some("Enter") || !self.has_install_screen() {
            return false;
        }
        let first = screen(&self.view().engine.install).and_then(|said| said.choices.first().map(|choice| choice.0));
        if let Some(Choice::Install) = first {
            self.choose_of_install(Choice::Install);
        }
        true
    }

    fn choose_of_install(&self, choice: Choice) {
        let Some(pages) = &self.pages else { return };
        match choice {
            Choice::Install => pages.install(),
            Choice::Stop => pages.stop_install(),
            Choice::InstallNewer => pages.install_newer(),
            Choice::Dismiss => pages.dismiss_newer(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices(said: Option<Said>) -> Vec<Choice> {
        said.into_iter().flat_map(|said| said.choices).map(|(choice, _)| choice).collect()
    }

    #[test]
    fn nothing_is_downloaded_unless_it_is_chosen() {
        assert_eq!(choices(screen(&Install::Asking)), [Choice::Install]);
        assert_eq!(choices(screen(&Install::Failed("no".into()))), [Choice::Install]);
        assert_eq!(choices(screen(&Install::Going(Progress::Unpacking))), [Choice::Stop]);
        assert!(choices(screen(&Install::Elsewhere)).is_empty());
        assert_eq!(screen(&Install::None), None);
    }

    #[test]
    fn a_newer_one_is_offered_over_the_page() {
        let newer = pinned();
        assert_eq!(choices(row(&Install::None, Some(&newer))), [Choice::InstallNewer, Choice::Dismiss]);
        assert_eq!(row(&Install::None, None), None);
        assert_eq!(row(&Install::Asking, Some(&newer)), None);
        assert_eq!(choices(row(&Install::NewerReady, None)), [Choice::Dismiss]);
    }

    #[test]
    fn the_button_under_a_point() {
        let place = Place { x: 10, y: 20, width: 30, height: 10 };
        let buttons = Buttons(vec![(Choice::Stop, place)]);
        assert_eq!([buttons.at(10.0, 20.0), buttons.at(40.0, 20.0)], [Some(Choice::Stop), None]);
    }
}
