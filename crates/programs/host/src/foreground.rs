//! Who may put a window in front, and the only module that knows it: Windows
//! only lets the process that has the one in front, or whoever it says. The
//! panels have no window, but may show one of the system's, such as that to
//! choose a file. Elsewhere there is nothing to do.

use panel_protocol::{MouseAction, ToPanel};

/// Whether with `message` the user asks something of a panel, which may show
/// a window for it.
pub fn asks_something(message: &ToPanel) -> bool {
    match message {
        ToPanel::Key(_) => true,
        ToPanel::Mouse(mouse) => matches!(mouse.action, MouseAction::Press | MouseAction::Release),
        _ => false,
    }
}

/// Lets `process` put a window in front, until the user does something else.
#[cfg(windows)]
pub fn allow(process: u32) {
    // SAFETY: it has no requirements; if this process may not say so, it
    // changes nothing.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(process) };
}

#[cfg(not(windows))]
pub fn allow(_process: u32) {}

#[cfg(test)]
mod tests {
    use super::*;
    use panel_protocol::MouseInput;

    #[test]
    fn moving_over_a_panel_asks_nothing() {
        let mouse = |action| ToPanel::Mouse(MouseInput { action, ..MouseInput::default() });
        assert!(asks_something(&mouse(MouseAction::Press)) && asks_something(&ToPanel::Key(Default::default())));
        assert!(!asks_something(&mouse(MouseAction::Move)) && !asks_something(&ToPanel::FrameDone {}));
    }
}
