//! Which application a window of telier belongs to, for the desktop, and
//! the only module that knows how each system says it. On Wayland and X11,
//! the app_id and the WM_CLASS: without them, the desktop guesses, and
//! does not group the main window with the separate windows. Other systems take
//! it from the executable.

use winit::window::WindowAttributes;

/// `attributes`, with telier as the application of the window.
#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
pub fn as_telier(attributes: WindowAttributes) -> WindowAttributes {
    use crate::opcp;
    use winit::platform::wayland::WindowAttributesExtWayland;
    use winit::platform::x11::WindowAttributesExtX11;
    let attributes = WindowAttributesExtWayland::with_name(attributes, opcp::PROGRAM, "telier");
    WindowAttributesExtX11::with_name(attributes, opcp::PROGRAM, "telier")
}

/// `attributes`, with telier as the application of the window.
#[cfg(not(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android")))))]
pub fn as_telier(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}
