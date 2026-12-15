//! The tabs of the text panel: a file each, the one in front shown under
//! the tab bar (only there with more than one). A file delivered goes to
//! the tab that shows it, if one does; else to a new tab when asked, or when
//! the one in front has changes not written; else it takes the place of
//! the one in front. Ctrl+W closes the one in front (with changes not
//! written, only when asked again), Ctrl+Tab and Ctrl+PageUp/PageDown go
//! through them, and the `+` or Ctrl+O opens files chosen in the system's
//! window, each in a new tab. The pane closes with its last tab.

use crate::keeping::{self, Kept};
use crate::Text;
use file_choosing::{choose, Request};
use panel_toolkit::{
    Bus, Clipboard, DrawContext, KeyInput, Loss, MouseAction, MouseInput, PanelApp, Showing, TextArea, Waker,
};
use pixel_canvas::{Canvas, Typeface};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};
use syntax_highlighting::Grammars;
use web_toolbar::tab_bar::{self, TabAction, TabBar, TabPart};

/// What a tab with changes not written says when it is asked to close.
const PLAIN_TEXT: &str = "text/plain";
const CLOSE_AGAIN: &str = "not written: close it again to lose the changes";

/// Where the pointer was pressed: on the tabs (and which part) or on the
/// text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Tabs(Option<TabPart>),
    Text,
}

pub struct TextPanel {
    tabs: Vec<Text>,
    /// The tab in front.
    front: usize,
    tab_bar: TabBar,
    /// The panel's width and scale.
    slot: (u32, f32),
    held: Option<Held>,
    hovered: Option<TabPart>,
    /// Whether the pointer is over the tabs.
    over_tabs: bool,
    /// The tab with changes not written that was asked to close once.
    asked_to_close: Option<usize>,
    /// The files being chosen with the `+`, until they are.
    choosing: Option<Receiver<Result<Vec<PathBuf>, String>>>,
    waker: Option<Waker>,
    font: Rc<dyn Typeface>,
    grammars: Rc<Grammars>,
    closing: bool,
}

/// The tab a step takes to, among `count` with `front` in front.
fn stepped(front: usize, count: usize, forward: bool) -> usize {
    let count = count.max(1);
    if forward {
        (front + 1) % count
    } else {
        (front + count - 1) % count
    }
}

impl TextPanel {
    pub fn new(first: Text) -> Self {
        let (font, grammars) = (first.font.clone(), first.grammars.clone());
        TextPanel {
            tabs: vec![first],
            front: 0,
            tab_bar: TabBar::default(),
            slot: (1, 1.0),
            held: None,
            hovered: None,
            over_tabs: false,
            asked_to_close: None,
            choosing: None,
            waker: None,
            font,
            grammars,
            closing: false,
        }
    }

    fn front(&self) -> &Text {
        &self.tabs[self.front]
    }

    fn front_mut(&mut self) -> &mut Text {
        &mut self.tabs[self.front]
    }

    /// A tab for the file at `path`, read and watched.
    fn tab(&self, path: PathBuf) -> Text {
        let mut text = Text::new(path, self.font.clone(), self.grammars.clone());
        if let Some(waker) = &self.waker {
            text.start(waker.clone());
        }
        text
    }

    /// Where the tab bar is, with the tabs there are now.
    fn lay_out(&mut self) {
        let (width, scale) = self.slot;
        self.tab_bar = TabBar::new(width, scale, self.tabs.len(), self.front);
    }

    /// Brings a tab to the front.
    fn show(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.front = index;
            self.lay_out();
        }
    }

    /// Opens, shows or closes a tab.
    fn change(&mut self, action: TabAction) {
        match action {
            TabAction::New => self.choose_files(),
            TabAction::Show(index) => self.show(index),
            TabAction::Close(index) => self.close(index),
        }
    }

    /// Closes a tab; one with changes not written, only when asked again.
    fn close(&mut self, index: usize) {
        let Some(tab) = self.tabs.get_mut(index) else { return };
        if tab.editor.modified() && self.asked_to_close != Some(index) {
            tab.notice = Some(CLOSE_AGAIN.into());
            self.show(index);
            self.asked_to_close = Some(index);
            return;
        }
        self.asked_to_close = None;
        self.tabs.remove(index).forget_copy();
        if self.tabs.is_empty() {
            self.closing = true;
            return;
        }
        if index < self.front {
            self.front -= 1;
        }
        self.show(self.front.min(self.tabs.len() - 1));
    }

    /// Shows the file at `path`: in the tab that shows it, or in a new one
    /// with `new_tab`, or in the place of the one in front unless it has
    /// changes not written.
    fn open(&mut self, path: &str, media_type: Option<&str>, new_tab: bool) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.shows(path.as_ref())) {
            return self.show(index);
        }
        let front = self.front();
        let waiting = front.path.as_os_str().is_empty();
        if !waiting && (new_tab || front.editor.modified()) {
            let tab = self.tab(PathBuf::new());
            self.tabs.insert(self.front + 1, tab);
            self.show(self.front + 1);
        }
        self.front_mut().open(path, media_type);
    }

    /// Asks the user for files in the system's window, without waiting.
    fn choose_files(&mut self) {
        let Some(waker) = self.waker.clone() else { return };
        if self.choosing.is_some() {
            return;
        }
        let (sender, receiver) = channel();
        self.choosing = Some(receiver);
        std::thread::spawn(move || {
            let request = Request { title: "Open files".into(), several: true, extensions: Vec::new() };
            let _ = sender.send(choose(&request));
            waker.wake();
        });
    }

    /// The files chosen, each in a new tab, once they are.
    fn take_chosen(&mut self) {
        let Some(chosen) = self.choosing.as_ref().and_then(|receiver| receiver.try_recv().ok()) else { return };
        self.choosing = None;
        match chosen {
            Ok(paths) => {
                for path in paths {
                    self.open(&path.to_string_lossy(), None, true);
                }
            }
            Err(error) => self.front_mut().notice = Some(format!("files cannot be chosen: {error}")),
        }
    }

    /// The keys of the tabs. Returns whether it was one.
    fn tab_key(&mut self, key: &KeyInput) -> bool {
        if !key.ctrl || key.alt {
            return false;
        }
        let letter = key.base.as_deref().or(key.text.as_deref()).map(str::to_lowercase);
        let action = match (key.key.as_deref(), letter.as_deref()) {
            (Some("Tab"), _) => TabAction::Show(stepped(self.front, self.tabs.len(), !key.shift)),
            (Some("PageDown"), _) if !key.shift => TabAction::Show(stepped(self.front, self.tabs.len(), true)),
            (Some("PageUp"), _) if !key.shift => TabAction::Show(stepped(self.front, self.tabs.len(), false)),
            (_, Some("w")) if !key.shift => TabAction::Close(self.front),
            (_, Some("o")) if !key.shift => TabAction::New,
            _ => return false,
        };
        self.change(action);
        true
    }

    /// The pointer: on the tab bar, or on the text below it, where it stays
    /// from a press to its release.
    fn pointer(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        let top = self.tab_bar.height();
        let on_tabs = match self.held {
            Some(held) => matches!(held, Held::Tabs(_)),
            None => mouse.y < f64::from(top),
        };
        let part = self.tab_bar.hit(mouse.x, mouse.y);
        let hovered = part.filter(|_| on_tabs);
        let changed = (hovered, on_tabs) != (self.hovered, self.over_tabs);
        (self.hovered, self.over_tabs) = (hovered, on_tabs);
        if on_tabs {
            let action = match (mouse.action, mouse.button) {
                (MouseAction::Press, Some(button)) => {
                    let (kept, action) = tab_bar::pressed(part, button);
                    self.held = Some(Held::Tabs(kept));
                    action
                }
                (MouseAction::Release, button) => {
                    let pressed = match self.held.take() {
                        Some(Held::Tabs(pressed)) => pressed,
                        _ => None,
                    };
                    tab_bar::released(pressed, part, button)
                }
                _ => None,
            };
            if let Some(action) = action {
                self.change(action);
            }
            return true;
        }
        match mouse.action {
            MouseAction::Press => self.held = Some(Held::Text),
            MouseAction::Release => self.held = None,
            MouseAction::Move => {}
        }
        let below = MouseInput { y: mouse.y - f64::from(top), ..*mouse };
        self.front_mut().pointer(&below, bus) || changed
    }
}

impl PanelApp for TextPanel {
    fn gives(&self) -> Vec<&'static str> {
        vec![PLAIN_TEXT]
    }

    /// The text of the tab in front, as it is here, also what is not
    /// written.
    fn give(&mut self, media_type: &str) -> Option<Vec<u8>> {
        (media_type == PLAIN_TEXT).then(|| self.front().editor.text().into_bytes())
    }

    fn start(&mut self, waker: Waker) {
        for tab in &mut self.tabs {
            tab.start(waker.clone());
        }
        self.waker = Some(waker);
    }

    fn wake(&mut self) -> bool {
        for tab in &mut self.tabs {
            if tab.changed_on_disk() {
                tab.read_again();
            }
        }
        self.take_chosen();
        true
    }

    fn accepts(&self) -> Vec<&'static str> {
        vec!["text/*"]
    }

    fn deliver(&mut self, path: &str, media_type: Option<&str>, new_tab: bool) -> bool {
        self.open(path, media_type, new_tab);
        true
    }

    fn restore(&mut self, state: &str) {
        let kept = keeping::kept_tabs(state);
        let tabs: Vec<Text> = kept
            .tabs
            .into_iter()
            .map(|kept: Kept| {
                let mut tab = self.tab(PathBuf::new());
                tab.restore_kept(kept);
                tab
            })
            .collect();
        if !tabs.is_empty() {
            self.tabs = tabs;
            self.show(kept.front.min(self.tabs.len() - 1));
        }
    }

    fn state(&mut self) -> Option<String> {
        keeping::state(&mut self.tabs, self.front)
    }

    fn losing(&self) -> Vec<Loss> {
        let unsaved = self.tabs.iter().any(|tab| tab.editor.modified());
        unsaved.then_some(Loss::Unsaved).into_iter().collect()
    }

    fn resize(&mut self, width: u32, _height: u32, scale: f32) {
        self.slot = (width, scale);
        self.lay_out();
    }

    fn scroll(&mut self, lines: i32) -> bool {
        self.front_mut().scroll(lines)
    }

    fn key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        let is_closing = self.asked_to_close.is_some();
        if self.tab_key(key) {
            return true;
        }
        // Asked to close once, and then something else.
        if is_closing {
            self.asked_to_close = None;
        }
        self.front_mut().press(key, bus)
    }

    fn mouse(&mut self, input: &MouseInput, bus: &mut Bus) -> bool {
        self.pointer(input, bus)
    }

    fn clipboard(&mut self, text: &str, _which: Clipboard, _bus: &mut Bus) -> bool {
        self.front_mut().paste(text)
    }

    fn control(&mut self, name: &str) -> bool {
        self.front_mut().control(name)
    }

    fn controls_on(&self) -> Vec<String> {
        self.front().controls_on()
    }

    fn text_area(&self) -> Option<TextArea> {
        let area = self.front().caret?;
        Some(TextArea { y: area.y + self.tab_bar.height(), ..area })
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let top = self.tab_bar.height().max(0) as u32;
        let start = ((top * canvas.width) as usize).min(canvas.pixels.len());
        let mut below = Canvas {
            pixels: &mut canvas.pixels[start..],
            width: canvas.width,
            height: canvas.height.saturating_sub(top),
        };
        self.tabs[self.front].paint(&mut below, context);
        let labels: Vec<String> = self.tabs.iter().map(|tab| tab.title().unwrap_or_default()).collect();
        self.tab_bar.draw(canvas, context, &labels, self.hovered);
    }

    fn title(&self) -> Option<String> {
        self.front().title()
    }

    fn showing(&self) -> Option<Showing> {
        self.front().showing()
    }

    fn pointer_shape(&self) -> Option<String> {
        Some(if self.over_tabs || self.front().pointer_off_text { "default" } else { "text" }.into())
    }

    fn done(&self) -> bool {
        self.closing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_round_the_tabs() {
        assert_eq!([stepped(2, 3, true), stepped(0, 3, false), stepped(0, 1, true)], [0, 2, 0]);
    }
}
