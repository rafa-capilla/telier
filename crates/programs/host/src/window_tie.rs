//! How a separate window is attached to the main one, and the only module
//! that knows how each system says it: on Windows, the main window owns it;
//! on macOS, it is a child window of the main one. Either way the system
//! minimizes and restores it with the main window and keeps it above it.
//! On Linux it stays on its own: winit 0.30 makes a parent on X11 a window
//! inside the other, and has no parent on Wayland (`xdg_toplevel.set_parent`).

use winit::window::{Window, WindowAttributes};

/// `attributes`, of a window that belongs to `main`.
#[cfg(target_os = "windows")]
pub fn attached_to(attributes: WindowAttributes, main: &Window) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match main.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => attributes.with_owner_window(handle.hwnd.get()),
        _ => attributes,
    }
}

/// `attributes`, of a window that belongs to `main`.
#[cfg(target_os = "macos")]
pub fn attached_to(attributes: WindowAttributes, main: &Window) -> WindowAttributes {
    use winit::raw_window_handle::HasWindowHandle;
    match main.window_handle() {
        // SAFETY: the handle is of a live window, and the main window
        // outlives the separate ones: the app lets go of them first
        // (`App::release_windows`).
        Ok(handle) => unsafe { attributes.with_parent_window(Some(handle.as_raw())) },
        Err(_) => attributes,
    }
}

/// `attributes`, of a window that belongs to `main`.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn attached_to(attributes: WindowAttributes, _main: &Window) -> WindowAttributes {
    attributes
}
