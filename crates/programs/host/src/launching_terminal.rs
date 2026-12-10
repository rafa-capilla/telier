//! The terminal telier is launched from, and the only module that knows how
//! to let go of it: on Unix, the window goes on in another process, in a
//! session of its own, so that the shell has its prompt back and closing the
//! terminal does not close the window. What it says goes to a log. With its
//! errors sent elsewhere (a file, a pipe, the journal), it stays.

/// Launches the window apart from the terminal, if there is one. Returns
/// whether it did, and then this process has nothing else to do.
#[cfg(unix)]
pub fn let_go(arguments: &[String]) -> std::io::Result<bool> {
    use std::io::IsTerminal;
    use std::os::unix::process::CommandExt;
    if !std::io::stderr().is_terminal() {
        return Ok(false);
    }
    let log = log_file()?;
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.args(arguments).stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log);
    // SAFETY: between the fork and the launch it only calls setsid, which is
    // async-signal-safe and takes no memory.
    unsafe {
        command.pre_exec(|| match libc::setsid() {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    command.spawn()?;
    Ok(true)
}

#[cfg(not(unix))]
pub fn let_go(_arguments: &[String]) -> std::io::Result<bool> {
    Ok(false)
}

/// How long the log gets before it starts again.
#[cfg(unix)]
const LOG_LIMIT: u64 = 1024 * 1024;

#[cfg(unix)]
fn log_file() -> std::io::Result<std::fs::File> {
    let folder = system_folders::state_folder().unwrap_or_else(system_folders::runtime_folder);
    std::fs::create_dir_all(&folder)?;
    let path = folder.join("telier.log");
    if std::fs::metadata(&path).is_ok_and(|log| log.len() > LOG_LIMIT) {
        std::fs::remove_file(&path)?;
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)
}
