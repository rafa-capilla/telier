//! The system's fonts, and the only crate that knows where they are: as
//! fontconfig finds them on Linux, and by the names of those that come with
//! the system on Windows and macOS.

mod typeface;

use fontdue::Font;
use pixel_canvas::Typeface;
use typeface::{Face, SystemTypeface};

/// What text is written with: the system's font of a pattern
/// ("sans-serif", "monospace:bold"…), with its other fonts for what it
/// lacks, or that font alone if they cannot be read.
pub fn typeface_matching(pattern: &str) -> Option<Box<dyn Typeface>> {
    let mut parts = pattern.split(':');
    let family = family_of(parts.next().unwrap_or_default())?;
    let styles: Vec<&str> = parts.collect();
    let face = Face { family, bold: styles.contains(&"bold"), italic: styles.contains(&"italic") };
    match SystemTypeface::new(face) {
        Some(typeface) => Some(Box::new(typeface)),
        None => try_font_matching(pattern).map(|font| Box::new(font) as Box<dyn Typeface>),
    }
}

/// The family a generic one ("sans-serif", "monospace") is, as fontconfig
/// says; on Windows and macOS, the one that comes with the system.
#[cfg(not(any(windows, target_os = "macos")))]
fn family_of(generic: &str) -> Option<String> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{family[0]}", generic]).output().ok()?;
    String::from_utf8(out.stdout).ok().filter(|family| !family.is_empty())
}

#[cfg(any(windows, target_os = "macos"))]
fn family_of(generic: &str) -> Option<String> {
    match generic {
        "monospace" => monospace_family().map(str::to_string),
        "" | "sans-serif" => Some(if cfg!(windows) { "Segoe UI" } else { "Helvetica Neue" }.to_string()),
        name => Some(name.to_string()),
    }
}

/// The family "monospace" is, where the system does not say it by itself.
pub fn monospace_family() -> Option<&'static str> {
    match std::env::consts::OS {
        "windows" => Some("Consolas"),
        "macos" => Some("Menlo"),
        _ => None,
    }
}

/// The font of a pattern ("monospace", "monospace:bold"…) alone, as
/// fontdue reads it; `None` if there is no usable font.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn try_font_matching(pattern: &str) -> Option<Font> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{file}", pattern]).output().ok()?;
    let bytes = std::fs::read(String::from_utf8(out.stdout).ok()?).ok()?;
    Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
}

/// The font of a pattern ("monospace", "monospace:bold"…) alone, as
/// fontdue reads it; `None` if there is no usable font.
#[cfg(any(windows, target_os = "macos"))]
pub fn try_font_matching(pattern: &str) -> Option<Font> {
    use fontdb::{Database, Family, Query, Style, Weight};
    static FONTS: std::sync::OnceLock<Database> = std::sync::OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        fonts.set_sans_serif_family(if cfg!(windows) { "Segoe UI" } else { "Helvetica Neue" });
        fonts.set_monospace_family(monospace_family().unwrap_or_default());
        fonts
    });
    let mut parts = pattern.split(':');
    let family = match parts.next()? {
        "" | "sans-serif" => Family::SansSerif,
        "monospace" => Family::Monospace,
        name => Family::Name(name),
    };
    let (mut weight, mut style) = (Weight::NORMAL, Style::Normal);
    for part in parts {
        match part {
            "bold" => weight = Weight::BOLD,
            "italic" => style = Style::Italic,
            _ => {}
        }
    }
    // Any other rather than none.
    let families = [family, Family::SansSerif, Family::Name("Arial")];
    let id = fonts.query(&Query { families: &families, weight, style, ..Query::default() })?;
    fonts.with_face_data(id, |bytes, index| {
        let settings = fontdue::FontSettings { collection_index: index, ..fontdue::FontSettings::default() };
        Font::from_bytes(bytes, settings).ok()
    })?
}
