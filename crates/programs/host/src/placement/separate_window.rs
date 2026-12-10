//! A pane in a separate window, of this host: the window, what it
//! draws on, and the pointer over it, which goes through [`crate::input`]
//! as in the main window. Plain windows, which every system
//! has; the tie of an attached one to the main window, where the system
//! has one, is [`window_tie`]'s.

use crate::input::Pointer;
use crate::window_chrome::{bar_height, ShownPane, WindowChrome};
use crate::{window_identity, window_tie};
use std::rc::Rc;
use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};
use workbench::geometry::Rect;
use workbench::open::PaneKey;
use workbench::separate_windows::{SeparatePane, WindowTie};

pub type SharedWindow = Rc<Window>;

/// The size a separate window opens with, in logical pixels.
const SIZE: (u32, u32) = (800, 600);

pub struct SeparateWindow {
    pub key: PaneKey,
    pub tie: WindowTie,
    pub window: SharedWindow,
    pub surface: softbuffer::Surface<SharedWindow, SharedWindow>,
    pub size: (u32, u32),
    pub scale: f64,
    /// What the pointer is doing over it.
    pub pointer: Pointer,
    /// The controls on the pane's bar, for what it shows.
    pub controls: usize,
    /// Where they end on the right: where the pane's name, or its pushpin,
    /// starts.
    pub controls_right: u32,
}

/// What a separate window is made with: with telier's own frame, none from
/// the system, and the pane's bar moves it; attached to `main` if `tie` says.
fn attributes(title: &str, own_frame: bool, tie: WindowTie, main: Option<&Window>) -> WindowAttributes {
    let attributes = Window::default_attributes()
        .with_title(title)
        .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1))
        .with_decorations(!own_frame);
    // The same application as the main window: the desktop groups them.
    let attributes = window_identity::as_telier(attributes);
    match (tie, main) {
        (WindowTie::Attached, Some(main)) => window_tie::attached_to(attributes, main),
        _ => attributes,
    }
}

impl SeparateWindow {
    /// Opens the window of `pane`, attached to `main` if its tie says so.
    pub fn open(
        event_loop: &ActiveEventLoop,
        pane: SeparatePane,
        title: &str,
        own_frame: bool,
        main: Option<&Window>,
    ) -> Result<Self, String> {
        let window = Rc::new(
            event_loop
                .create_window(attributes(title, own_frame, pane.tie, main))
                .map_err(|error| format!("cannot create a window: {error}"))?,
        );
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|context| softbuffer::Surface::new(&context, window.clone()))
            .map_err(|error| format!("cannot draw in a window: {error}"))?;
        let size = window.inner_size();
        Ok(Self {
            key: pane.key,
            tie: pane.tie,
            surface,
            size: (size.width, size.height),
            scale: window.scale_factor(),
            window,
            pointer: Pointer::default(),
            controls: 0,
            controls_right: 0,
        })
    }

    pub fn pane(&self) -> SeparatePane {
        SeparatePane { key: self.key, tie: self.tie }
    }

    /// The pane's place: the whole window, with its bar on top.
    pub fn slot(&self) -> ShownPane {
        let (width, height) = self.size;
        ShownPane {
            key: self.key,
            rect: Rect { x: 0, y: 0, width, height },
            bar_height: bar_height(self.scale),
            floating: false,
            has_menu: true,
            separate: true,
            controls: self.controls,
            controls_right: self.controls_right,
            pin: None,
        }
    }

    /// Its parts, as the input sees them.
    pub fn chrome(&self, own_frame: bool) -> WindowChrome {
        WindowChrome::of_separate(self.slot(), self.size, self.scale, own_frame)
    }
}

/// Which separate windows to open and which to close, for the panes `wanted` in
/// them when those of `shown` have one; a pane whose tie changed gets
/// another window.
pub fn windows_to_change(shown: &[SeparatePane], wanted: &[SeparatePane]) -> (Vec<SeparatePane>, Vec<SeparatePane>) {
    let to_open = wanted.iter().filter(|key| !shown.contains(key)).copied().collect();
    let to_close = shown.iter().filter(|key| !wanted.contains(key)).copied().collect();
    (to_open, to_close)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_windows_follow_the_panes_in_them_and_their_ties() {
        let detached = |key| SeparatePane { key, tie: WindowTie::Detached };
        let attached = |key| SeparatePane { key, tie: WindowTie::Attached };
        assert_eq!(
            windows_to_change(&[detached(1), detached(2)], &[detached(2), detached(3)]),
            (vec![detached(3)], vec![detached(1)])
        );
        assert_eq!(windows_to_change(&[detached(1)], &[attached(1)]), (vec![attached(1)], vec![detached(1)]));
        assert_eq!(windows_to_change(&[], &[]), (vec![], vec![]));
    }
}
