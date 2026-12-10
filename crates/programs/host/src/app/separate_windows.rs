//! The panes in separate windows: opening and closing those windows as
//! the workbench has them, what reaches them, and painting them. Each
//! shows its pane with its bar, which moves the window, opens the pane's
//! menu and closes the pane; the pointer goes through [`crate::input`], as
//! in the main window ([`super::pointer`]).

use super::App;
use crate::panel_icon::PanelIcon;
use crate::placement::separate_window::{windows_to_change, SeparateWindow};
use crate::window_chrome::font_size;
use crate::window_painting::{self, FloatingLayer, MenuView, Overlays, PaneBarStyle, PaneView};
use std::num::NonZeroU32;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use workbench::commands::PaneCommand;
use workbench::open::PaneKey;
use workbench::separate_windows::SeparatePane;

impl App {
    pub(super) fn separate_window(&self, key: PaneKey) -> Option<&SeparateWindow> {
        self.separate_windows.iter().find(|separate| separate.key == key)
    }

    fn separate_window_title(&self, key: PaneKey) -> String {
        match (self.workbench.pane(key), self.panels.get(key)) {
            (Some(identity), Some(process)) => {
                window_painting::separate_window_title(&identity.name, &identity.kind, &process.title)
            }
            _ => String::new(),
        }
    }

    /// Opens a window for each pane the workbench has in one, and closes
    /// those of the panes that left.
    pub(super) fn sync_separate_windows(&mut self, event_loop: &ActiveEventLoop) {
        let shown: Vec<SeparatePane> = self.separate_windows.iter().map(SeparateWindow::pane).collect();
        let (to_open, to_close) = windows_to_change(&shown, &self.workbench.separate_panes());
        if to_open.is_empty() && to_close.is_empty() {
            return;
        }
        let closing: Vec<PaneKey> = to_close.iter().map(|separate| separate.key).collect();
        self.separate_windows.retain(|separate| !closing.contains(&separate.key));
        self.focused_separate_window = self.focused_separate_window.filter(|key| !closing.contains(key));
        for pane in to_open {
            let title = self.separate_window_title(pane.key);
            match SeparateWindow::open(event_loop, pane, &title, self.chrome.own_frame, self.window.as_deref()) {
                Ok(separate) => self.separate_windows.push(separate),
                Err(error) => {
                    eprintln!("telier: {error}");
                    self.close_pane(pane.key, event_loop);
                }
            }
        }
        self.configure_all();
        self.send_focus();
    }

    /// Repaints where pane `key` is shown.
    pub(super) fn redraw_pane(&self, key: Option<PaneKey>) {
        match key.and_then(|key| self.separate_window(key)) {
            Some(separate) => separate.window.request_redraw(),
            None => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
        }
    }

    pub(super) fn retitle_separate_window(&self, key: Option<PaneKey>) {
        if let Some(separate) = key.and_then(|key| self.separate_window(key)) {
            separate.window.set_title(&self.separate_window_title(separate.key));
        }
    }

    pub(super) fn separate_window_event(&mut self, index: usize, event: WindowEvent, event_loop: &ActiveEventLoop) {
        let key = self.separate_windows[index].key;
        match event {
            WindowEvent::CloseRequested => self.run(PaneCommand::Close(key), event_loop),
            WindowEvent::RedrawRequested => self.paint_separate_window(index),
            WindowEvent::Resized(size) if size.width == 0 || size.height == 0 => {}
            WindowEvent::Resized(size) => {
                self.separate_windows[index].size = (size.width, size.height);
                self.configure_all();
                self.separate_windows[index].window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.separate_windows[index].scale = scale_factor;
                self.configure_all();
            }
            WindowEvent::Focused(focused) => {
                let had_it = self.focused_separate_window == Some(key);
                match (focused, had_it) {
                    (true, _) => self.focused_separate_window = Some(key),
                    (false, true) => self.focused_separate_window = None,
                    (false, false) => return,
                }
                self.send_focus();
                self.redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer_moved(Some(key), position.x, position.y, event_loop)
            }
            WindowEvent::CursorLeft { .. } => self.pointer_left(Some(key)),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::MouseInput { state, button, .. } => self.button_changed(Some(key), state, button, event_loop),
            WindowEvent::MouseWheel { delta, .. } => self.wheel_turned(Some(key), delta, event_loop),
            // Already down when the window got the focus: it was not pressed
            // here.
            WindowEvent::KeyboardInput { is_synthetic: true, event, .. } if event.state.is_pressed() => {}
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => match self.alert {
                Some(_) => self.key_event(&event, event_loop),
                None => self.send_key(&event, key),
            },
            WindowEvent::Ime(event) => self.input_method_event(event, key),
            _ => {}
        }
    }

    fn paint_separate_window(&mut self, index: usize) {
        let Some(identity) = self.workbench.pane(self.separate_windows[index].key).cloned() else { return };
        let icon = self.panels.kinds().icon(&identity.kind).cloned();
        let palette = *self.palette();
        let menu_layout = self.menu_rows_in(Some(self.separate_windows[index].key));
        let controls: Vec<(PanelIcon, bool)> = self
            .control_views(self.separate_windows[index].key)
            .into_iter()
            .map(|(icon, on)| (icon.clone(), on))
            .collect();
        let separate = &mut self.separate_windows[index];
        let (Some(process), Some(width), Some(height)) =
            (self.panels.get(separate.key), NonZeroU32::new(separate.size.0), NonZeroU32::new(separate.size.1))
        else {
            return;
        };
        let slot = separate.slot();
        let pane = PaneView {
            rect: slot.rect,
            title: window_painting::pane_title(&identity.kind, &process.title),
            tag: Some(window_painting::PaneTag { name: &identity.name, icon: icon.as_ref() }),
            frame: process.frame,
            pixels: &process.frame_copy,
            has_bar: true,
            has_menu: true,
            pin: None,
            controls: controls.iter().map(|(icon, on)| (icon, *on)).collect(),
        };
        let pane_bar = PaneBarStyle {
            height: slot.bar_height,
            font: self.bar_font.as_deref().map(|font| (font, font_size(separate.scale))),
        };
        let menu_parts = self.menu.as_ref().zip(menu_layout).map(|(menu, layout)| menu.parts(layout));
        let menu =
            menu_parts.as_ref().map(|(rect, rows, selected)| MenuView { rect: *rect, rows, selected: *selected });
        let hovered_bar_button = separate.pointer.hovered.bar_button.map(|(_, button)| (0, button));
        // Framed as a floating pane, as the dialog is: the outline sets it
        // apart from what is beside the window.
        let floating = FloatingLayer { first: Some(0), modal: None };
        let overlays = Overlays { hovered_bar_button, menu, palette, floating, ..Overlays::default() };
        let focus = (self.focused_separate_window == Some(separate.key)).then_some(0);
        let border = (2.0 * separate.scale).round().max(1.0) as u32;
        if let Err(error) = separate.surface.resize(width, height) {
            eprintln!("telier: cannot resize the surface: {error}");
            return;
        }
        let mut buffer = match separate.surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(error) => {
                eprintln!("telier: no surface buffer: {error}");
                return;
            }
        };
        window_painting::paint_window(&mut buffer, separate.size, &[pane], focus, border, &pane_bar, &overlays);
        if let Err(error) = buffer.present() {
            eprintln!("telier: cannot present: {error}");
        }
    }
}
