//! What the pane downloads: the browser leaves each file apart, with a name
//! of its own, and when it is whole it goes to the user's folder.

use std::path::PathBuf;

/// How many at once: a page does not need anyone to ask for one.
const MOST: usize = 10;
/// How many are shown.
pub const SHOWN: usize = 3;
/// How many of those that ended are remembered.
const KEPT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Going { received: u64, total: u64 },
    Saved(PathBuf),
    Stopped(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub id: String,
    pub name: String,
    pub progress: Progress,
}

impl Download {
    pub fn is_going(&self) -> bool {
        matches!(self.progress, Progress::Going { .. })
    }

    /// What is said of it.
    pub fn label(&self) -> String {
        match &self.progress {
            Progress::Going { received, total } if *total > 0 => {
                format!("{} · {} %", self.name, (received.min(total) * 100) / total)
            }
            Progress::Going { received, .. } => format!("{} · {}", self.name, size(*received)),
            Progress::Saved(path) => format!("{} · saved: click to open its folder", path.display()),
            Progress::Stopped(why) => format!("{} · {why}", self.name),
        }
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} kB", bytes / 1000),
        _ => format!("{} MB", bytes / 1_000_000),
    }
}

/// The downloads, the last one first.
#[derive(Debug, Default)]
pub struct Downloads(Vec<Download>);

impl Downloads {
    /// Those shown.
    pub fn shown(&self) -> &[Download] {
        &self.0[..self.0.len().min(SHOWN)]
    }

    /// Takes one that begins. Returns whether it can: the browser's name
    /// for it is that of its file.
    pub fn begin(&mut self, id: &str, suggested: &str) -> bool {
        let is_name = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-');
        if !is_name || self.0.iter().filter(|download| download.is_going()).count() >= MOST {
            return false;
        }
        let progress = Progress::Going { received: 0, total: 0 };
        self.0.insert(0, Download { id: id.to_string(), name: safe_name(suggested), progress });
        self.0.truncate(MOST + KEPT);
        true
    }

    pub fn get(&self, id: &str) -> Option<&Download> {
        self.0.iter().find(|download| download.id == id)
    }

    pub fn set(&mut self, id: &str, progress: Progress) {
        if let Some(download) = self.0.iter_mut().find(|download| download.id == id) {
            download.progress = progress;
        }
    }

    pub fn dismiss(&mut self, id: &str) {
        self.0.retain(|download| download.id != id);
    }

    /// The browser is gone.
    pub fn stop_all(&mut self) {
        for download in self.0.iter_mut().filter(|download| download.is_going()) {
            download.progress = Progress::Stopped("stopped: the browser closed".into());
        }
    }
}

/// `suggested` as the name of a file: never another folder, nor hidden, nor
/// too long.
fn safe_name(suggested: &str) -> String {
    let clean: String =
        suggested.chars().map(|character| if is_allowed(character) { character } else { '_' }).collect();
    let name = clean.trim().trim_start_matches('.').trim();
    // Windows takes these away from the end, and a name could hide how it ends.
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return "download".into();
    }
    let reserved = is_reserved(name).then(|| format!("_{name}"));
    let name = reserved.as_deref().unwrap_or(name);
    // What is cut is the middle: the extension says what it is.
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && extension.len() <= 20 => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    let mut short = String::new();
    for character in stem.chars() {
        if short.len() + character.len_utf8() + extension.len() > 200 {
            break;
        }
        short.push(character);
    }
    short + &extension
}

/// Whether Windows takes it for a device, whatever its extension.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"));
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || numbered.is_some_and(|number| {
            matches!(number, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
        })
}

/// Not what separates folders, nor what hides how a name ends.
fn is_allowed(character: char) -> bool {
    let turns_text = matches!(character, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    !character.is_control() && !turns_text && !matches!(character, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_their_folder() {
        for (suggested, name) in [
            ("a b.txt", "a b.txt"),
            ("../../etc/passwd", "_.._etc_passwd"),
            ("..", "download"),
            ("", "download"),
            (".bashrc", "bashrc"),
            (" .hidden ", "hidden"),
            ("a\\b\n.sh", "a_b_.sh"),
            ("a.exe. .", "a.exe"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("company.txt", "company.txt"),
            ("photo\u{202e}gpj.exe", "photo_gpj.exe"),
        ] {
            assert_eq!(safe_name(suggested), name, "{suggested:?}");
        }
        let long = safe_name(&format!("{}.pdf", "ñ".repeat(500)));
        assert!(long.len() <= 200 && long.ends_with("ñ.pdf"));
    }

    #[test]
    fn what_is_said() {
        let mut downloads = Downloads::default();
        assert!(downloads.begin("ab-1", "a.zip"));
        let label = |downloads: &Downloads| downloads.get("ab-1").unwrap().label();
        assert_eq!(label(&downloads), "a.zip · 0 kB");
        downloads.set("ab-1", Progress::Going { received: 50, total: 200 });
        assert_eq!(label(&downloads), "a.zip · 25 %");
        downloads.stop_all();
        assert_eq!(label(&downloads), "a.zip · stopped: the browser closed");
        downloads.dismiss("ab-1");
        assert!(downloads.shown().is_empty());
    }

    #[test]
    fn not_too_many_nor_with_a_strange_name() {
        let mut downloads = Downloads::default();
        assert!(!downloads.begin("../x", "a") && !downloads.begin("", "a"));
        assert!((0..MOST).all(|number| downloads.begin(&number.to_string(), "a")));
        assert!(!downloads.begin("99", "a"));
        downloads.set("0", Progress::Stopped("cancelled".into()));
        assert!(downloads.begin("99", "a"));
        assert_eq!(downloads.shown().len(), SHOWN);
    }
}
