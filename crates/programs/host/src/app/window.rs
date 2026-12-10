//! The window itself: creating it, its size, the pointer's shape, and
//! with telier's own frame its borders, title bar and buttons.

use super::App;
use crate::clipboard;
use crate::window_identity;
use crate::window_layout::{self, WindowBorder};
use std::rc::Rc;
use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::{CursorIcon, ResizeDirection, Window};
use workbench::open::PaneKey;

/// With telier's own frame: how near a side of the window resizes it, and
/// how far along it a corner reaches, in logical pixels.
pub(super) const BORDER: f64 = 5.0;
pub(super) const CORNER: f64 = 16.0;

pub(super) fn resize_direction(border: WindowBorder) -> ResizeDirection {
    match border {
        WindowBorder::North => ResizeDirection::North,
        WindowBorder::South => ResizeDirection::South,
        WindowBorder::East => ResizeDirection::East,
        WindowBorder::West => ResizeDirection::West,
        WindowBorder::NorthEast => ResizeDirection::NorthEast,
        WindowBorder::NorthWest => ResizeDirection::NorthWest,
        WindowBorder::SouthEast => ResizeDirection::SouthEast,
        WindowBorder::SouthWest => ResizeDirection::SouthWest,
    }
}

impl App {
    pub(super) fn create_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let state = self.window_state;
        let attributes = Window::default_attributes()
            .with_title("telier")
            .with_inner_size(LogicalSize::new(state.width, state.height))
            .with_maximized(state.maximized)
            .with_decorations(!self.chrome.own_frame);
        let attributes = window_identity::as_telier(attributes);
        let window = Rc::new(
            event_loop.create_window(attributes).map_err(|error| format!("cannot create the window: {error}"))?,
        );
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|context| softbuffer::Surface::new(&context, window.clone()))
            .map_err(|error| format!("cannot draw in the window: {error}"))?;
        self.surface = Some(surface);
        let size = window.inner_size();
        self.chrome.size = (size.width, size.height);
        self.chrome.scale = window.scale_factor();
        self.clipboard = clipboard::open(self.clipboard_backend.as_deref(), &window);
        // Elsewhere than on Linux, the window says what the desktop asks for.
        if let Some(theme) = window.theme() {
            self.system_theme_is(super::window_settings::theme_of(theme));
        }
        self.window = Some(window);
        self.bar_font = system_fonts::typeface_matching("sans-serif");
        if self.bar_font.is_none() {
            eprintln!("telier: no font for the pane bars");
        }
        Ok(())
    }

    pub(super) fn resized(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        self.chrome.size = (size.width, size.height);
        if let Some(window) = &self.window {
            // The size to come back to is the one it had unmaximized.
            self.window_state.maximized = window.is_maximized();
            if !self.window_state.maximized {
                let logical = size.to_logical::<f64>(self.chrome.scale);
                (self.window_state.width, self.window_state.height) =
                    (logical.width.round() as u32, logical.height.round() as u32);
            }
        }
        self.configure_all();
        self.redraw();
    }

    /// The window of winit of `window`: the main one, or the separate
    /// window of a pane.
    pub(super) fn winit_window(&self, window: Option<PaneKey>) -> Option<&Window> {
        match window {
            Some(key) => self.separate_window(key).map(|separate| separate.window.as_ref()),
            None => self.window.as_deref(),
        }
    }

    pub(super) fn set_cursor(&self, window: Option<PaneKey>, cursor: CursorIcon) {
        if let Some(shown) = self.winit_window(window) {
            shown.set_cursor(cursor);
        }
    }

    /// The side or corner of `window` under `(x, y)`, to resize it from:
    /// only with the own frame, and not while maximized.
    pub(super) fn border_at(&self, window: Option<PaneKey>, x: f64, y: f64) -> Option<WindowBorder> {
        let (size, scale) = match window {
            Some(key) => self.separate_window(key).map(|separate| (separate.size, separate.scale))?,
            None => (self.chrome.size, self.chrome.scale),
        };
        let maximized = self.winit_window(window).is_some_and(|shown| shown.is_maximized());
        if !self.chrome.own_frame || maximized {
            return None;
        }
        window_layout::border_at(size, x, y, BORDER * scale, CORNER * scale)
    }
}
