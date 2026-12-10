//! On Windows, the engine is a library that the program which CEF brings
//! loads, for the sandbox: both go in the folder of CEF, with one name.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The engine, which is next to this program.
const ENGINE: &str = "web_engine_cef.dll";
const BOOTSTRAP: &str = "bootstrap.exe";
const PROGRAM: &str = "telier-web-cef.exe";
const LIBRARY: &str = "telier-web-cef.dll";

/// Launches the engine of `profile` on a CEF, on its own.
pub fn launch_engine(cef: &Path, profile: &Path, address: &Path) -> io::Result<Child> {
    let engine = std::env::current_exe()?.with_file_name(ENGINE);
    let program = cef.join(PROGRAM);
    put(&cef.join(BOOTSTRAP), &program)?;
    put(&engine, &cef.join(LIBRARY))?;
    Command::new(program)
        .arg(profile)
        .arg(address)
        .env("TELIER_CEF", cef)
        .env_remove("TELIER_PANE")
        .env_remove("TELIER_SOCKET")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()
}

/// Copies `from` to `to`, unless it is already the same: one that runs cannot
/// be written over.
fn put(from: &Path, to: &Path) -> io::Result<()> {
    let wanted = std::fs::read(from)
        .map_err(|error| io::Error::new(error.kind(), format!("{} is missing: {error}", from.display())))?;
    if std::fs::read(to).is_ok_and(|there| there == wanted) {
        return Ok(());
    }
    std::fs::write(to, wanted)
}

/// Opens `url`, or a folder, with the user's own program for it.
pub fn open_outside(url: &str) -> io::Result<()> {
    // What it runs is of the system's choosing: only what is not a program.
    let is_web = ["http://", "https://"].iter().any(|scheme| url.to_ascii_lowercase().starts_with(scheme));
    if !is_web && !PathBuf::from(url).is_dir() {
        return Err(io::Error::other("it is not of the web, nor a folder"));
    }
    let wide = |text: &str| -> Vec<u16> { std::ffi::OsStr::new(text).encode_wide().chain([0]).collect() };
    let (verb, target) = (wide("open"), wide(url));
    // SAFETY: both texts end in zero and are alive during the call; the rest
    // may be null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // More than 32 is that it went well.
    match result as usize {
        ..=32 => Err(io::Error::other("Windows does not open it")),
        _ => Ok(()),
    }
}
