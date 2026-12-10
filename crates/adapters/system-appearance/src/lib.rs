//! Whether the desktop asks for dark or light, and the only crate that
//! knows how it is told: on Linux, the setting of the desktop's portal
//! (`org.freedesktop.appearance`, `color-scheme`, by D-Bus), read and then
//! followed. Elsewhere the window tells it (winit), and there is nothing
//! here. Another system is another module here, and nothing else changes.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::follow;

/// What the desktop asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preference {
    Dark,
    Light,
}

/// Elsewhere, the window tells it: nothing to follow here.
#[cfg(not(target_os = "linux"))]
pub fn follow(_on_change: impl Fn(Preference) + Send + 'static) {}

/// The preference that the portal's `color-scheme` stands for: 1 asks for
/// dark, 2 for light, and 0, none, goes with light, as most desktops do.
pub fn of_color_scheme(scheme: u32) -> Option<Preference> {
    match scheme {
        1 => Some(Preference::Dark),
        0 | 2 => Some(Preference::Light),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_color_scheme_of_the_portal() {
        assert_eq!(of_color_scheme(1), Some(Preference::Dark));
        assert_eq!((of_color_scheme(0), of_color_scheme(2)), (Some(Preference::Light), Some(Preference::Light)));
        assert_eq!(of_color_scheme(7), None);
    }
}
