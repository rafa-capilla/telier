//! On Unix, the engine is a program that finds CEF through the loader.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const ENGINE: &str = "telier-web-cef";
/// The engine, which is next to this program.
fn engine_program() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(ENGINE)).filter(|program| program.is_file())
}

/// Launches the engine of `profile` on a CEF, on its own.
pub fn launch_engine(cef: &Path, profile: &Path, address: &Path) -> io::Result<Child> {
    let program = engine_program().ok_or_else(|| io::Error::other("the engine (telier-web-cef) is missing"))?;
    // Apart from whoever launches it: it has the pages of other windows, and
    // what ends with one (its unit of systemd) would take its processes. That
    // needs the systemd of the user.
    let mut command = match system_folders::runtime_folder().join("systemd/private").exists() {
        true => {
            let mut command = Command::new("systemd-run");
            command.args(["--user", "--scope", "--collect", "--quiet", "--"]).arg(program);
            command
        }
        false => Command::new(program),
    };
    command
        .arg(profile)
        .arg(address)
        .env("TELIER_CEF", cef)
        .env("LD_LIBRARY_PATH", cef)
        .env_remove("TELIER_PANE")
        .env_remove("TELIER_SOCKET")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()
}

/// Opens `url` with the user's own browser.
pub fn open_outside(url: &str) -> io::Result<()> {
    let mut process = Command::new("xdg-open")
        .arg(url)
        .env_remove("TELIER_PANE")
        .env_remove("TELIER_SOCKET")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    // Waited for, so that it does not stay as a zombie.
    std::thread::spawn(move || process.wait());
    Ok(())
}
