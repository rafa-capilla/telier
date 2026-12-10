//! The common dialog of Windows.

use crate::Request;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_NODEREFERENCELINKS, OPENFILENAMEW,
};

/// How long what is chosen can be, in units of UTF-16.
const MOST: usize = 64 * 1024;

/// Shows the window, and waits for the user. None, if nothing was chosen.
pub fn choose(request: &Request) -> Result<Vec<PathBuf>, String> {
    let _com = Com::start();
    let mut chosen = vec![0u16; MOST];
    let filter = filter(&request.extensions);
    let title: Vec<u16> = request.title.encode_utf16().chain([0]).collect();
    // Shortcuts are followed unless the page may take several of them.
    let several = if request.several { OFN_ALLOWMULTISELECT | OFN_NODEREFERENCELINKS } else { 0 };
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: chosen.as_mut_ptr(),
        nMaxFile: MOST as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | several,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: the texts end in zero, the buffer is as long as it is said, and
    // all of them are alive during the call.
    if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
        return Ok(paths(&chosen));
    }
    // SAFETY: it has no requirements.
    match unsafe { CommDlgExtendedError() } {
        // The user closed it.
        0 => Ok(Vec::new()),
        code => Err(format!("Windows does not show the window (error {code})")),
    }
}

/// To choose a folder there is no window yet.
pub fn choose_folder(_title: &str) -> Result<Option<PathBuf>, String> {
    Err("there is no window for it on this system yet".into())
}

/// COM in this thread, which the window is made of.
struct Com(bool);

impl Com {
    fn start() -> Self {
        // SAFETY: the reserved argument is null, and what is started is ended
        // in this same thread, when this goes.
        Self(unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } >= 0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: it was started in this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// The kinds offered: pairs of a name and its patterns, each ending in zero,
/// and another zero at the end.
fn filter(extensions: &[String]) -> Vec<u16> {
    let patterns: Vec<String> = extensions.iter().map(|extension| format!("*.{extension}")).collect();
    let mut text = String::new();
    if !patterns.is_empty() {
        text += &format!("{}\0{}\0", patterns.join(", "), patterns.join(";"));
    }
    text += "*\0*.*\0\0";
    text.encode_utf16().collect()
}

/// What was chosen: a path, or a folder and the names of those in it, each
/// ending in zero.
fn paths(chosen: &[u16]) -> Vec<PathBuf> {
    let parts: Vec<OsString> =
        chosen.split(|unit| *unit == 0).take_while(|part| !part.is_empty()).map(OsString::from_wide).collect();
    match parts.as_slice() {
        [folder, names @ ..] if !names.is_empty() => {
            names.iter().map(|name| PathBuf::from(folder).join(name)).collect()
        }
        parts => parts.iter().map(PathBuf::from).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn one_or_several() {
        assert_eq!(paths(&units("C:\\a\\b.png\0\0\0")), [PathBuf::from("C:\\a\\b.png")]);
        let several = paths(&units("C:\\a\0b.png\0ñ.png\0\0"));
        assert_eq!(several, [PathBuf::from("C:\\a\\b.png"), PathBuf::from("C:\\a\\ñ.png")]);
        assert!(paths(&[0, 0]).is_empty());
    }

    #[test]
    fn kinds_of_file() {
        assert_eq!(filter(&[]), units("*\0*.*\0\0"));
        let some = filter(&["png".into(), "jpg".into()]);
        assert_eq!(some, units("*.png, *.jpg\0*.png;*.jpg\0*\0*.*\0\0"));
    }
}
