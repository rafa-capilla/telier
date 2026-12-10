//! The portal of the desktop (D-Bus).

use crate::Request;
use std::collections::HashMap;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// Shows the window, and waits for the user. None, if nothing was chosen.
pub fn choose(request: &Request) -> Result<Vec<PathBuf>, String> {
    shown(request, false)
}

/// The same, to choose a folder.
pub fn choose_folder(title: &str) -> Result<Option<PathBuf>, String> {
    let request = Request { title: title.into(), ..Request::default() };
    Ok(shown(&request, true)?.into_iter().next())
}

fn shown(request: &Request, is_folder: bool) -> Result<Vec<PathBuf>, String> {
    ask(request, is_folder).map_err(|error| match error {
        zbus::Error::MethodError(name, _, _) if name.as_str().ends_with("ServiceUnknown") => {
            "this desktop has no portal for it (xdg-desktop-portal)".to_string()
        }
        error => error.to_string(),
    })
}

fn ask(request: &Request, is_folder: bool) -> zbus::Result<Vec<PathBuf>> {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let connection = Connection::session()?;
    let token = format!("telier{}_{}", std::process::id(), LAST.fetch_add(1, Ordering::Relaxed));
    let sender = connection.unique_name().map(|name| name.trim_start_matches(':').replace('.', "_"));
    // It is listened to before asking: the answer may be quick.
    let expected = format!("{OBJECT}/request/{}/{token}", sender.unwrap_or_default());
    let waiting = Proxy::new(&connection, SERVICE, expected, REQUEST)?;
    let mut answers = waiting.receive_signal("Response")?;
    let mut options: HashMap<&str, Value> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("directory", Value::from(is_folder));
    options.insert("multiple", Value::from(request.several));
    if !request.extensions.is_empty() {
        let globs: Vec<(u32, String)> = request.extensions.iter().map(|name| (0, glob(name))).collect();
        let all = vec![(0u32, "*".to_string())];
        options.insert("filters", Value::from(vec![(request.extensions.join(", "), globs), ("*".to_string(), all)]));
    }
    let chooser = Proxy::new(&connection, SERVICE, OBJECT, CHOOSER)?;
    let _: OwnedObjectPath = chooser.call("OpenFile", &("", request.title.as_str(), options))?;
    let Some(answer) = answers.next() else { return Ok(Vec::new()) };
    let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    let addresses = results.get("uris").filter(|_| code == 0).and_then(|value| value.try_clone().ok());
    let addresses: Vec<String> = addresses.and_then(|value| value.try_into().ok()).unwrap_or_default();
    Ok(addresses.iter().filter_map(|address| path_of(address)).collect())
}

/// What matches an extension, in capitals or not.
fn glob(extension: &str) -> String {
    let letters = extension.chars().map(|letter| {
        let (lower, upper) = (letter.to_ascii_lowercase(), letter.to_ascii_uppercase());
        if lower == upper {
            letter.to_string()
        } else {
            format!("[{lower}{upper}]")
        }
    });
    format!("*.{}", letters.collect::<String>())
}

/// The path of a `file://` address, whose bytes may be written as `%20`.
fn path_of(address: &str) -> Option<PathBuf> {
    let mut rest = address.strip_prefix("file://")?.as_bytes();
    let mut path = Vec::new();
    while let Some((first, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| *first == b'%');
        let byte = code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
        path.push(byte.unwrap_or(*first));
        rest = if byte.is_some() { &after[2..] } else { after };
    }
    path.starts_with(b"/").then(|| PathBuf::from(std::ffi::OsString::from_vec(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_addresses() {
        assert_eq!(path_of("file:///a%20b/%C3%B1.png"), Some(PathBuf::from("/a b/ñ.png")));
        assert_eq!(path_of("file:///100%"), Some(PathBuf::from("/100%")));
        assert_eq!([path_of("file://host/a"), path_of("https://a.b")], [None, None]);
    }

    #[test]
    fn extensions_in_capitals_too() {
        assert_eq!(glob("mp4"), "*.[mM][pP]4");
    }
}
