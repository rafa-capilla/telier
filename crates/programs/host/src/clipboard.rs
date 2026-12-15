//! The clipboards (the usual one and the primary selection), for the
//! panels, which have no window of their own. A swappable piece: each
//! backend is listed in [`BACKENDS`], and `[clipboard] backend` in the
//! configuration picks one; if it cannot start, the next ones are tried.

use base64::prelude::{Engine, BASE64_STANDARD};
#[cfg(target_os = "linux")]
use linux::{command, wayland};
use panel_protocol::Clipboard as Which;
use panel_protocol::Copied;
use settings::pieces;
use winit::window::Window;

pub trait Clipboard {
    fn set(&mut self, which: Which, text: &str) -> Result<(), String>;
    /// Puts bytes of `media_type` (`image/png`…) on a clipboard, for other
    /// programs to paste.
    fn set_bytes(&mut self, which: Which, media_type: &str, bytes: &[u8]) -> Result<(), String>;
    /// The first type a clipboard has that `types` take (media ranges, as
    /// in [`crate::media_types`]), with its bytes; none if it has none.
    fn get_bytes(&mut self, which: Which, types: &[String]) -> Result<Option<(String, Vec<u8>)>, String>;

    /// What a panel asked for: bytes of the first of `types` there is, or
    /// else the text.
    fn get_any(&mut self, which: Which, types: &[String]) -> Result<Copied, String> {
        if types.is_empty() {
            return self.get(which).map(|text| Copied::Text { text });
        }
        match self.get_bytes(which, types)? {
            Some((media_type, bytes)) => Ok(Copied::Bytes { media_type, data: BASE64_STANDARD.encode(bytes) }),
            None => self.get(which).map(|text| Copied::Text { text }),
        }
    }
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

    fn set_bytes(&mut self, _which: Which, media_type: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(format!("{media_type} is only copied on Linux for now"))
    }

    fn get_bytes(&mut self, _which: Which, _types: &[String]) -> Result<Option<(String, Vec<u8>)>, String> {
        Ok(None)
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

        /// smithay-clipboard only has text: the rest goes through wl-copy.
        fn set_bytes(&mut self, which: Which, media_type: &str, bytes: &[u8]) -> Result<(), String> {
            Commands { wayland: true }.set_bytes(which, media_type, bytes)
        }

        fn get_bytes(&mut self, which: Which, types: &[String]) -> Result<Option<(String, Vec<u8>)>, String> {
            Commands { wayland: true }.get_bytes(which, types)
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
        /// The program and its arguments, to copy (`set`) or to paste, with
        /// the media type of what is copied or pasted if it is not text.
        fn command_line(&self, which: Which, set: bool, media_type: Option<&str>) -> Vec<String> {
            let primary = which == Which::Primary;
            let mut arguments: Vec<&str> = match (self.wayland, set) {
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
            };
            if let Some(media_type) = media_type {
                arguments.extend([if self.wayland { "--type" } else { "-t" }, media_type]);
            }
            arguments.into_iter().map(String::from).collect()
        }

        /// The program and its arguments that list the types a clipboard
        /// has, one per line.
        fn types_line(&self, which: Which) -> Vec<String> {
            match self.wayland {
                true => self
                    .command_line(which, false, None)
                    .into_iter()
                    .filter(|part| part != "--no-newline")
                    .chain(["--list-types".to_string()])
                    .collect(),
                false => self.command_line(which, false, Some("TARGETS")),
            }
        }

        /// What `command_line` writes.
        fn output(command_line: &[String]) -> Result<Vec<u8>, String> {
            let out = Command::new(&command_line[0])
                .args(&command_line[1..])
                .output()
                .map_err(|error| format!("{}: {error}", command_line[0]))?;
            Ok(out.stdout)
        }

        /// Runs `command_line` with `bytes` as its input.
        fn copy(command_line: &[String], bytes: &[u8]) -> Result<(), String> {
            let mut child = Command::new(&command_line[0])
                .args(&command_line[1..])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .map_err(|error| format!("{}: {error}", command_line[0]))?;
            child.stdin.take().expect("piped").write_all(bytes).map_err(|error| error.to_string())?;
            // It may stay behind to serve the clipboard; reap it from a thread.
            std::thread::spawn(move || child.wait());
            Ok(())
        }
    }

    impl Clipboard for Commands {
        fn set(&mut self, which: Which, text: &str) -> Result<(), String> {
            Self::copy(&self.command_line(which, true, None), text.as_bytes())
        }

        fn set_bytes(&mut self, which: Which, media_type: &str, bytes: &[u8]) -> Result<(), String> {
            Self::copy(&self.command_line(which, true, Some(media_type)), bytes)
        }

        fn get(&mut self, which: Which) -> Result<String, String> {
            // An empty clipboard is not an error.
            Self::output(&self.command_line(which, false, None))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        }

        fn get_bytes(&mut self, which: Which, types: &[String]) -> Result<Option<(String, Vec<u8>)>, String> {
            let listed = String::from_utf8_lossy(&Self::output(&self.types_line(which))?).into_owned();
            let Some(media_type) = crate::media_types::first_taken(types, listed.lines().map(str::trim)) else {
                return Ok(None);
            };
            let bytes = Self::output(&self.command_line(which, false, Some(media_type)))?;
            Ok(Some((media_type.to_string(), bytes)))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn commands_per_display() {
            let commands = Commands { wayland: true };
            assert_eq!(commands.command_line(Which::Clipboard, true, None), ["wl-copy"]);
            assert_eq!(commands.command_line(Which::Primary, false, None), ["wl-paste", "--no-newline", "--primary"]);
            let image = Some("image/png");
            assert_eq!(commands.command_line(Which::Clipboard, true, image), ["wl-copy", "--type", "image/png"]);
            let x = Commands { wayland: false };
            assert_eq!(x.command_line(Which::Primary, true, None), ["xclip", "-selection", "primary"]);
            assert_eq!(
                x.command_line(Which::Clipboard, false, image),
                ["xclip", "-selection", "clipboard", "-o", "-t", "image/png"]
            );
            assert_eq!(
                commands.command_line(Which::Clipboard, false, image),
                ["wl-paste", "--no-newline", "--type", "image/png"]
            );
            assert_eq!(commands.types_line(Which::Primary), ["wl-paste", "--primary", "--list-types"]);
            assert_eq!(x.types_line(Which::Clipboard), ["xclip", "-selection", "clipboard", "-o", "-t", "TARGETS"]);
            assert_eq!(
                x.command_line(Which::Clipboard, true, image),
                ["xclip", "-selection", "clipboard", "-t", "image/png"]
            );
        }
    }
}
