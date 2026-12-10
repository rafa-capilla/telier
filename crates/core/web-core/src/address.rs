//! What a pane is asked to show, from what was typed or given as its
//! argument: a page of the web, or a file of this machine.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Address {
    /// A page of the web, with the user's profile.
    Web(String),
    /// A file, as its absolute path: it never sees the profile.
    File(String),
}

impl Address {
    /// Understands `text` as it is typed, with relative paths from `folder`
    /// if `is_file` says that there is such a file. Only the web and files:
    /// the browser's own pages and scripts are refused.
    pub fn parse(text: &str, folder: &Path, is_file: impl Fn(&Path) -> bool) -> Result<Self, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("no address".into());
        }
        if starts_with_scheme(text, "http://") || starts_with_scheme(text, "https://") {
            return Ok(Self::Web(text.to_string()));
        }
        if starts_with_scheme(text, "file://") {
            let path = text["file://".len()..].split(['?', '#']).next().unwrap_or_default();
            return match file_of_url(&percent_decode(path), cfg!(windows)) {
                Some(path) => Ok(Self::File(path)),
                None => Err(format!("not a file of this machine: {text}")),
            };
        }
        let path = folder.join(text);
        if cfg!(windows) && is_of_network(&path.to_string_lossy()) {
            return Err(format!("not a file of this machine: {text}"));
        }
        if is_file(&path) {
            return Ok(Self::File(path.to_string_lossy().into_owned()));
        }
        if text.contains(char::is_whitespace) {
            return Err(format!("not an address: {text}"));
        }
        let host_end = text.find(['/', '?', '#']).unwrap_or(text.len());
        let (host, port) = text[..host_end].split_once(':').unwrap_or((&text[..host_end], ""));
        let port_is_number = port.chars().all(|character| character.is_ascii_digit());
        let is_local = host == "localhost" || host.starts_with("127.");
        if host.is_empty() || !port_is_number || !(is_local || host.contains('.')) {
            return Err(format!("not an address: {text}"));
        }
        Ok(Self::Web(format!("{}://{text}", if is_local { "http" } else { "https" })))
    }

    /// Understands `url`, which is whole: not the path of a file.
    pub fn of_url(url: &str) -> Result<Self, String> {
        Self::parse(url, Path::new("/"), |_| false)
    }

    /// The address as the browser takes it.
    pub fn url(&self) -> String {
        match self {
            Self::Web(url) => url.clone(),
            Self::File(path) => format!("file://{}", url_path(path, cfg!(windows))),
        }
    }
}

/// The file that the path of an address says. On Windows it is always of a
/// drive: the rest are of the network, which would be told who the user is.
fn file_of_url(path: &str, windows: bool) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    if !windows {
        return Some(path.to_string());
    }
    has_drive(rest).then(|| rest.replace('/', "\\"))
}

/// What goes after `file://` for a file.
fn url_path(path: &str, windows: bool) -> String {
    match path.get(..2).filter(|_| windows && has_drive(path)) {
        Some(drive) => format!("/{drive}{}", percent_encode(&path[2..].replace('\\', "/"))),
        None => percent_encode(path),
    }
}

/// Whether it starts with a drive of Windows and goes on from its root.
fn has_drive(path: &str) -> bool {
    let mut characters = path.chars();
    let letter = characters.next().is_some_and(|letter| letter.is_ascii_alphabetic());
    letter && characters.next() == Some(':') && characters.next().is_some_and(|slash| matches!(slash, '/' | '\\'))
}

/// Whether, on Windows, it is of another machine or of a device.
fn is_of_network(path: &str) -> bool {
    let mut characters = path.chars();
    let is_slash = |character: Option<char>| matches!(character, Some('/' | '\\'));
    is_slash(characters.next()) && is_slash(characters.next())
}

fn starts_with_scheme(text: &str, scheme: &str) -> bool {
    text.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme))
}

fn percent_encode(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let pair = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match pair.filter(|_| bytes[index] == b'%').and_then(|pair| u8::from_str_radix(pair, 16).ok()) {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The extension a file needs for the browser to show it as `media_type`,
/// if it has another one.
pub fn missing_extension(path: &Path, media_type: Option<&str>) -> Option<&'static str> {
    let essence = media_type?.split(';').next()?.trim().to_ascii_lowercase();
    let accepted: &[&'static str] = match essence.as_str() {
        "text/html" => &["html", "htm"],
        "application/xhtml+xml" => &["xhtml", "xht"],
        "application/pdf" => &["pdf"],
        "image/svg+xml" => &["svg"],
        _ => return None,
    };
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.is_some_and(|extension| accepted.contains(&extension.as_str())) {
        true => None,
        false => Some(accepted[0]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Address, String> {
        Address::parse(text, Path::new("/nowhere"), |_| false)
    }

    #[test]
    fn addresses_of_the_web() {
        for (typed, url) in [
            ("https://example.com/a?b#c", "https://example.com/a?b#c"),
            ("HTTP://example.com", "HTTP://example.com"),
            (" example.com/path ", "https://example.com/path"),
            ("localhost:3000", "http://localhost:3000"),
            ("localhost", "http://localhost"),
            ("127.0.0.1:80/x", "http://127.0.0.1:80/x"),
            ("example.com:8443", "https://example.com:8443"),
        ] {
            assert_eq!(parse(typed), Ok(Address::Web(url.into())), "{typed}");
        }
    }

    #[test]
    fn what_is_refused() {
        for typed in [
            "",
            "  ",
            "javascript:alert(1)",
            "chrome://settings",
            "data:text/html,x",
            "two words",
            "word",
            "file://x/y",
        ] {
            assert!(parse(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn files_of_windows() {
        let file = |path: &str| file_of_url(path, true);
        assert_eq!(file("/C:/a b/ñ.html").as_deref(), Some("C:\\a b\\ñ.html"));
        for refused in ["//host/a", "/host/a", "/C:", "/C:a", "///host/a", "C:/a", "/\\host\\a"] {
            assert_eq!(file(refused), None, "{refused}");
        }
        assert_eq!(url_path("C:\\a b\\ñ.html", true), "/C:/a%20b/%C3%B1.html");
        assert!(["\\\\host\\a", "//host/a", "\\\\?\\C:\\a", "/\\host"].into_iter().all(is_of_network));
        assert!(!is_of_network("C:\\a") && !is_of_network("\\a"));
    }

    #[cfg(not(windows))]
    #[test]
    fn files_there_and_back() {
        let address = parse("file:///tmp/a%20b%C3%B1.html#part").unwrap();
        assert_eq!(address, Address::File("/tmp/a bñ.html".into()));
        assert_eq!(address.url(), "file:///tmp/a%20b%C3%B1.html");
        assert_eq!(percent_decode("100%"), "100%");
        let here = Path::new("/here");
        let is_there = |path: &Path| path == Path::new("/here/page.html");
        assert_eq!(Address::parse("page.html", here, is_there), Ok(Address::File("/here/page.html".into())));
        assert_eq!(Address::parse("gone.html", here, is_there), Ok(Address::Web("https://gone.html".into())));
    }

    #[test]
    fn extensions_by_media_type() {
        assert_eq!(missing_extension(Path::new("/x/page"), Some("text/html; charset=utf-8")), Some("html"));
        assert_eq!(missing_extension(Path::new("/x/page.HTM"), Some("text/html")), None);
        assert_eq!(missing_extension(Path::new("/x/doc.txt"), Some("application/pdf")), Some("pdf"));
        assert_eq!(missing_extension(Path::new("/x/doc"), None), None);
    }
}
