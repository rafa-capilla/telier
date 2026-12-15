//! The panel: what the host sends goes to the page, and its frames are
//! drawn, with the address being typed and the page's questions over them.

mod bar_input;
mod download_rows;
mod install_screen;
mod page_menu;
mod painting;
mod questions;
mod restoring;
mod suggestions;
mod tabs;
mod writing;

use crate::engine::{Current, View};
use crate::input::{key as key_order, Pointer};
use crate::page::Pages;
use download_rows::Rows;
use install_screen::{Buttons, Choice};
use page_menu::PageMenu;
use panel_protocol::{Copied, ToHost};
use panel_toolkit::{
    Bus, Clipboard, DrawContext, KeyInput, MouseAction, MouseInput, PanelApp, ScrollInput, Showing, TextArea, Waker,
};
use pixel_canvas::Canvas;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use suggestions::Suggestions;
use web_core::address::{missing_extension, Address};
use web_core::tab::TabId;
use web_engine_protocol::ToEngine;
use web_toolbar::bar::{Bar, Part, Place};
use web_toolbar::field::{Field, Outcome};
use web_toolbar::tab_bar::{TabBar, TabPart};

/// Where a button was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Tabs(Option<TabPart>),
    Bar(Option<Part>),
    Suggestion(Option<usize>),
    Download,
    Menu,
    Install(Option<Choice>),
    Page,
}

pub struct Web {
    argument: Option<String>,
    view: Arc<Mutex<View>>,
    pages: Option<Pages>,
    pointer: Pointer,
    tab_bar: TabBar,
    bar: Bar,
    /// The pane, in pixels, and its scale.
    slot: (u32, u32, f32),
    /// The address being typed.
    typing: Option<Field>,
    /// The part of the bar under the pointer.
    hovered: Option<Part>,
    hovered_tab: Option<TabPart>,
    suggestions: Suggestions,
    download_rows: Rows,
    install_buttons: Buttons,
    page_menu: Option<PageMenu>,
    /// The answer being typed to a question of a tab, and where it is.
    prompt: Option<(TabId, Field)>,
    prompt_place: Place,
    /// Where the pointer is, and where it last pressed the page.
    pointed: (f64, f64),
    pressed: (i32, i32),
    /// Who has the pointer while a button is held.
    held: Option<Held>,
    /// The font of the bar, as of the last draw.
    /// How far each letter of the address goes, as last painted, and the
    /// scale it was painted at: to find the one under the pointer.
    advances: (f32, HashMap<char, f32>),
    /// What is wrong with the address that was typed.
    mistake: Option<String>,
    /// Copies made of what was delivered, to remove at the end.
    copies: Vec<PathBuf>,
    /// Whether the profile can be used.
    sessions: bool,
    /// Whether the developer tools can be opened.
    devtools: bool,
}

impl Web {
    pub fn new(argument: Option<String>) -> Self {
        Self {
            argument,
            view: Arc::new(Mutex::new(View::new(&system_folders::runtime_folder()))),
            pages: None,
            pointer: Pointer::default(),
            tab_bar: TabBar::default(),
            bar: Bar::default(),
            slot: (0, 0, 1.0),
            typing: None,
            hovered: None,
            hovered_tab: None,
            suggestions: Suggestions::default(),
            download_rows: Rows::default(),
            install_buttons: Buttons::default(),
            page_menu: None,
            prompt: None,
            prompt_place: Place::default(),
            pointed: (0.0, 0.0),
            pressed: (0, 0),
            held: None,
            advances: (0.0, HashMap::new()),
            mistake: None,
            copies: Vec::new(),
            sessions: true,
            devtools: true,
        }
    }

    fn view(&self) -> MutexGuard<'_, View> {
        self.view.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn current(&self) -> Option<Current> {
        self.view().front().current.clone()
    }

    fn open(&mut self, text: &str) {
        let folder = std::env::current_dir().unwrap_or_default();
        match (Address::parse(text, &folder, Path::is_file), &self.pages) {
            (Ok(address), Some(pages)) => {
                pages.open(address);
                self.stop_typing();
            }
            (Err(mistake), _) => {
                self.stop_typing();
                self.mistake = Some(mistake);
                self.typing = Some(Field::selecting(text));
            }
            (Ok(_), None) => {}
        }
    }

    fn reload(&mut self) {
        match self.current() {
            Some(current) => current.send(ToEngine::Reload { page: current.page }),
            None => {
                if let Some(pages) = &self.pages {
                    pages.open_again();
                }
            }
        }
    }

    /// A key while an address is typed.
    fn type_address(&mut self, key: &KeyInput, bus: &mut Bus) {
        if self.suggestion_key(key) {
            return;
        }
        let Some(field) = &mut self.typing else { return };
        let before = field.text();
        match field.key(key) {
            Outcome::Edited => {
                self.mistake = None;
                if field.text() != before {
                    self.suggest();
                }
            }
            Outcome::Accept => {
                let text = field.text();
                self.open(&text);
            }
            Outcome::Leave => self.stop_typing(),
            Outcome::Paste => bus.ask(&ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec![] }),
            Outcome::Copy(text) if text.is_empty() => {}
            Outcome::Copy(text) => {
                bus.ask(&ToHost::ClipboardSet { content: Copied::Text { text }, which: Clipboard::Clipboard })
            }
        }
    }

    /// The keys that are the panel's. Returns whether it was one.
    fn shortcut(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        let letter = key.text.as_deref().map(str::to_lowercase);
        match (key.key.as_deref(), letter.as_deref()) {
            (_, Some("l")) if key.ctrl => self.edit_address(),
            (Some("F5"), _) => self.reload(),
            (Some("F12"), _) => self.inspect(0, 0),
            (_, Some("i")) if key.ctrl && key.shift => self.inspect(0, 0),
            (_, Some("r")) if key.ctrl => self.reload(),
            (Some("ArrowLeft"), _) if key.alt => self.travel(false),
            (Some("ArrowRight"), _) if key.alt => self.travel(true),
            (_, Some("v")) if key.ctrl => bus.ask(&ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec![] }),
            (_, Some("c")) if key.ctrl => self.copy(bus),
            (_, Some("x")) if key.ctrl => {
                self.copy(bus);
                return false;
            }
            _ => return false,
        }
        true
    }

    fn travel(&self, forward: bool) {
        if let Some(pages) = &self.pages {
            pages.travel(forward);
        }
    }

    fn copy(&self, bus: &mut Bus) {
        let selected = self.pages.as_ref().and_then(Pages::selected);
        if let Some(text) = selected.filter(|text| !text.is_empty()) {
            bus.ask(&ToHost::ClipboardSet { content: Copied::Text { text }, which: Clipboard::Clipboard });
        }
    }

    /// `path`, or a copy with the extension its type needs.
    fn readable(&mut self, path: &str, media_type: Option<&str>) -> std::io::Result<PathBuf> {
        let path = std::path::absolute(path)?;
        let Some(extension) = missing_extension(&path, media_type) else { return Ok(path) };
        let name = format!("telier-web-{}-{}.{extension}", std::process::id(), self.copies.len());
        let copy = system_folders::runtime_folder().join(name);
        std::fs::copy(&path, &copy)?;
        self.copies.push(copy.clone());
        Ok(copy)
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.copies.iter().for_each(|copy| drop(std::fs::remove_file(copy)));
    }
}

impl PanelApp for Web {
    fn accepts(&self) -> Vec<&'static str> {
        vec!["text/html", "application/xhtml+xml", "application/pdf", "image/svg+xml"]
    }

    fn start(&mut self, waker: Waker) {
        let configuration = settings::Config::load().web;
        (self.sessions, self.devtools) = (configuration.sessions, configuration.devtools);
        self.pages = Some(Pages::new(self.view.clone(), waker, self.sessions, configuration.updates));
    }

    fn restore(&mut self, state: &str) {
        self.restore_tabs(state);
    }

    fn state(&mut self) -> Option<String> {
        self.state_now()
    }

    fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.slot = (width, height, scale);
        let is_first = {
            let mut view = self.view();
            view.screen_scale = f64::from(scale);
            view.size == (0, 0)
        };
        self.lay_out();
        // The browser starts with the scale of the screen, known only now.
        match self.argument.take().filter(|_| is_first) {
            Some(argument) => self.open(&argument),
            None if !is_first => {}
            None if self.view().front().url.is_empty() => self.typing = Some(Field::default()),
            None => self.pages.iter().for_each(Pages::open_if_waiting),
        }
    }

    fn key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        self.view().notice = None;
        if self.answer_dialog(key, bus) || self.menu_key(key, bus) {
            return true;
        }
        if self.tab_key(key) {
            return true;
        }
        if self.typing.is_some() {
            self.type_address(key, bus);
            return true;
        }
        if !self.install_key(key) && !self.shortcut(key, bus) {
            if let Some(current) = self.current() {
                current.send(ToEngine::Key { page: current.page, key: key_order(key) });
            }
        }
        true
    }

    fn clipboard(&mut self, text: &str, _which: Clipboard, _bus: &mut Bus) -> bool {
        let text = if self.typing.is_some() { text.trim() } else { text };
        self.write(text);
        true
    }

    fn compose(&mut self, text: &str, caret: usize) -> bool {
        self.compose_in_page(text, caret);
        false
    }

    fn commit(&mut self, text: &str, _bus: &mut Bus) -> bool {
        self.write(text);
        true
    }

    fn text_area(&self) -> Option<TextArea> {
        self.written_area()
    }

    fn mouse(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        self.pointed = (mouse.x, mouse.y);
        if self.mouse_on_menu(mouse, bus) || self.mouse_on_install(mouse) {
            return true;
        }
        if mouse.action == MouseAction::Press {
            self.view().notice = None;
        }
        if self.mouse_on_suggestions(mouse) || self.mouse_on_downloads(mouse) {
            (self.hovered, self.hovered_tab) = (None, None);
            return true;
        }
        let top = f64::from(self.bar.bottom());
        let on_tabs = match self.held {
            Some(held) => matches!(held, Held::Tabs(_)),
            None => mouse.y < f64::from(self.tab_bar.height()),
        };
        let on_bar = !on_tabs
            && match self.held {
                Some(held) => held != Held::Page,
                None => mouse.y < top,
            };
        let hovered = self.bar.hit(mouse.x, mouse.y).filter(|_| on_bar);
        let hovered_tab = self.tab_bar.hit(mouse.x, mouse.y).filter(|_| on_tabs);
        let changed = (hovered, hovered_tab) != (self.hovered, self.hovered_tab);
        (self.hovered, self.hovered_tab) = (hovered, hovered_tab);
        if on_tabs {
            self.mouse_on_tabs(mouse);
            return true;
        }
        if on_bar {
            self.mouse_on_bar(mouse);
            return true;
        }
        match mouse.action {
            MouseAction::Press => {
                self.held = Some(Held::Page);
                self.pressed = (mouse.x as i32, mouse.y as i32);
                self.stop_typing();
            }
            MouseAction::Release => self.held = None,
            MouseAction::Move => {}
        }
        if let Some(current) = self.current() {
            let mouse = self.pointer.event(mouse, f64::from(self.slot.2), top, Instant::now());
            current.send(ToEngine::Mouse { page: current.page, mouse });
        }
        changed || mouse.action == MouseAction::Press
    }

    fn pointer_shape(&self) -> Option<String> {
        let over_bar = matches!(self.held, Some(Held::Bar(_) | Held::Tabs(_) | Held::Suggestion(_)))
            || self.suggestions.chosen.is_some()
            || self.page_menu.is_some()
            || self.has_install_screen()
            || self.hovered.is_some()
            || self.hovered_tab.is_some();
        let shape = match (over_bar, self.hovered) {
            (true, Some(Part::Address)) => "text".to_string(),
            (true, _) => "default".to_string(),
            (false, _) => self.view().front().pointer.clone(),
        };
        Some(if shape.is_empty() { "default".to_string() } else { shape })
    }

    fn wheel(&mut self, wheel: &ScrollInput) -> bool {
        let closes_menu = self.page_menu.take().is_some();
        if let Some(current) = self.current() {
            current.send(self.pointer.wheel(current.page, wheel));
        }
        closes_menu
    }

    fn wake(&mut self) -> bool {
        self.lay_out();
        self.follow_prompt();
        self.open_asked_menu();
        true
    }

    fn deliver(&mut self, path: &str, media_type: Option<&str>, new_tab: bool) -> bool {
        match self.readable(path, media_type) {
            Ok(path) => {
                let path = path.to_string_lossy().into_owned();
                // Before the pane has a size, it waits for it.
                if self.view().size == (0, 0) {
                    self.argument = Some(Address::File(path).url());
                } else {
                    self.open_in_tab(Address::File(path), new_tab);
                }
            }
            Err(error) => self.view().front_mut().problem = Some(format!("cannot read it: {error}")),
        }
        true
    }

    fn title(&self) -> Option<String> {
        let view = self.view();
        let front = view.front();
        // Nothing was opened yet: the host has a title of its own.
        (front.id > 0 || !front.title.is_empty() || !front.url.is_empty()).then(|| tabs::label(front))
    }

    fn showing(&self) -> Option<Showing> {
        match Address::of_url(&self.view().front().url) {
            Ok(Address::File(path)) => Some(Showing { path, media_type: None }),
            _ => None,
        }
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        self.paint(canvas, context);
    }
}
