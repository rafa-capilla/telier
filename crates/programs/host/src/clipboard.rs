//! The clipboards (the usual one and the primary selection), for the
//! panels, which have no window of their own. A swappable piece: each
//! backend is listed in [`BACKENDS`], and `[clipboard] backend` in the
//! configuration picks one; if it cannot start, the next ones are tried.

#[cfg(target_os = "linux")]
use linux::{command, wayland};
use panel_protocol::Clipboard as Which;
use settings::pieces;
use winit::window::Window;

pub trait Clipboard {
    fn set(&mut self, which: Which, text: &str) -> Result<(), String>;
    fn get(&mut self, which: Which) -> Result<String, String>;
}

pub type Open = fn(&Window) -> Result<Box<dyn Clipboard>, String>;

/// The available backends, by name; the first is the default.
#[cfg(target_os = "linux")]
pub const BACKENDS: &[(&str, Open)] = &[("wayland", wayland), ("command", command)];

/// The available backends, by name; the first is the default.
#[cfg(not(target_os = "linux"))]
pub const BACKENDS: &[(&str, Open)] = &[("system", system)];

/// The clipboard asked for, or the first one that starts after it.
pub fn open(wanted: Option<&str>, window: &Window) -> Option<Box<dyn Clipboard>> {
    let (name, _, why) = pieces::choose("clipboard", BACKENDS, wanted);
    if let Some(why) = why {
        eprintln!("telier: {why}");
    }
    let first = BACKENDS.iter().position(|(backend_name, _)| *backend_name == name).unwrap_or(0);
    for (backend_name, open) in BACKENDS[first..].iter().chain(&BACKENDS[..first]) {
        match open(window) {
            Ok(clipboard) => return Some(clipboard),
            Err(error) => eprintln!("telier: the {backend_name} clipboard cannot start: {error}"),
        }
    }
    None
}

/// The system's own (arboard). There is no primary selection.
#[cfg(not(target_os = "linux"))]
struct System(arboard::Clipboard);

#[cfg(not(target_os = "linux"))]
fn system(_window: &Window) -> Result<Box<dyn Clipboard>, String> {
    Ok(Box::new(System(arboard::Clipboard::new().map_err(|error| error.to_string())?)))
}

#[cfg(not(target_os = "linux"))]
impl Clipboard for System {
    fn set(&mut self, which: Which, text: &str) -> Result<(), String> {
        match which {
            Which::Clipboard => self.0.set_text(text).map_err(|error| error.to_string()),
            Which::Primary => Ok(()),
        }
    }

    fn get(&mut self, which: Which) -> Result<String, String> {
        match (which, self.0.get_text()) {
            (Which::Primary, _) | (_, Err(arboard::Error::ContentNotAvailable)) => Ok(String::new()),
            (Which::Clipboard, text) => text.map_err(|error| error.to_string()),
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Clipboard, Which};
    use std::io::Write;
    use std::process::{Command, Stdio};
    use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    use winit::window::Window;

    /// Wayland's own, through the window's connection (smithay-clipboard).
    struct Wayland(smithay_clipboard::Clipboard);

    pub fn wayland(window: &Window) -> Result<Box<dyn Clipboard>, String> {
        let handle = window.display_handle().map_err(|error| error.to_string())?;
        let RawDisplayHandle::Wayland(wayland_handle) = handle.as_raw() else { return Err("not on Wayland".into()) };
        // SAFETY: the display is the event loop's, and the host drops this
        // clipboard before it ends (`App::exiting`).
        Ok(Box::new(Wayland(unsafe { smithay_clipboard::Clipboard::new(wayland_handle.display.as_ptr()) })))
    }

    impl Clipboard for Wayland {
        fn set(&mut self, which: Which, text: &str) -> Result<(), String> {
            match which {
                Which::Clipboard => self.0.store(text),
                Which::Primary => self.0.store_primary(text),
            }
            Ok(())
        }

        fn get(&mut self, which: Which) -> Result<String, String> {
            match which {
                Which::Clipboard => self.0.load(),
                Which::Primary => self.0.load_primary(),
            }
            .map_err(|error| error.to_string())
        }
    }

    /// External programs: wl-copy and wl-paste on Wayland, xclip on X11.
    struct Commands {
        wayland: bool,
    }

    pub fn command(window: &Window) -> Result<Box<dyn Clipboard>, String> {
        let handle = window.display_handle().map_err(|error| error.to_string())?;
        Ok(Box::new(Commands { wayland: matches!(handle.as_raw(), RawDisplayHandle::Wayland(_)) }))
    }

    impl Commands {
        /// The program and its arguments, to copy (`set`) or to paste.
        fn command_line(&self, which: Which, set: bool) -> Vec<&'static str> {
            let primary = which == Which::Primary;
            match (self.wayland, set) {
                (true, true) => [&["wl-copy"][..], if primary { &["--primary"] } else { &[] }].concat(),
                (true, false) => {
                    [&["wl-paste", "--no-newline"][..], if primary { &["--primary"] } else { &[] }].concat()
                }
                (false, set) => {
                    let selection = if primary { "primary" } else { "clipboard" };
                    let mut arguments = vec!["xclip", "-selection", selection];
                    if !set {
                        arguments.push("-o");
                    }
                    arguments
                }
            }
        }
    }

    impl Clipboard for Commands {
        fn set(&mut self, which: Which, text: &str) -> Result<(), String> {
            let command_line = self.command_line(which, true);
            let mut child = Command::new(command_line[0])
                .args(&command_line[1..])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .map_err(|error| format!("{}: {error}", command_line[0]))?;
            child.stdin.take().expect("piped").write_all(text.as_bytes()).map_err(|error| error.to_string())?;
            // It may stay behind to serve the clipboard; reap it from a thread.
            std::thread::spawn(move || child.wait());
            Ok(())
        }

        fn get(&mut self, which: Which) -> Result<String, String> {
            let command_line = self.command_line(which, false);
            let out = Command::new(command_line[0])
                .args(&command_line[1..])
                .output()
                .map_err(|error| format!("{}: {error}", command_line[0]))?;
            // An empty clipboard is not an error.
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn commands_per_display() {
            let commands = Commands { wayland: true };
            assert_eq!(commands.command_line(Which::Clipboard, true), ["wl-copy"]);
            assert_eq!(commands.command_line(Which::Primary, false), ["wl-paste", "--no-newline", "--primary"]);
            let x = Commands { wayland: false };
            assert_eq!(x.command_line(Which::Primary, true), ["xclip", "-selection", "primary"]);
            assert_eq!(x.command_line(Which::Clipboard, false), ["xclip", "-selection", "clipboard", "-o"]);
        }
    }
}
