//! Who runs each process, when it started and which one started it, as
//! the protocol needs to check a report; the only module that asks the
//! system. On Linux, in `/proc`; elsewhere, nothing yet, so there is no
//! [`crate::Resumer`].

use osc7577::ProcessInspector;

pub struct Processes;

/// The user this program runs as.
pub fn current_user() -> Option<u32> {
    Processes.uid(std::process::id())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Processes;
    use osc7577::ProcessInspector;
    use std::path::PathBuf;

    /// The fields of `/proc/<pid>/stat` after the program's name (which may
    /// have spaces and parentheses), from the third: its state.
    fn stat_fields(pid: u32) -> Option<Vec<String>> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let (_, after_name) = stat.rsplit_once(')')?;
        Some(after_name.split_whitespace().map(str::to_string).collect())
    }

    impl ProcessInspector for Processes {
        fn uid(&self, pid: u32) -> Option<u32> {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
            let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
            // Real, effective, saved and file system: the effective one.
            line.split_whitespace().nth(1)?.parse().ok()
        }

        fn started(&self, pid: u32) -> Option<String> {
            // The 22nd field: the clock ticks from boot to its start.
            stat_fields(pid)?.get(19).cloned()
        }

        fn parent(&self, pid: u32) -> Option<u32> {
            stat_fields(pid)?.get(1)?.parse().ok()
        }
    }

    pub fn folder(pid: u32) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }
}

#[cfg(target_os = "linux")]
pub use linux::folder;

#[cfg(not(target_os = "linux"))]
impl ProcessInspector for Processes {
    fn uid(&self, _pid: u32) -> Option<u32> {
        None
    }

    fn started(&self, _pid: u32) -> Option<String> {
        None
    }

    fn parent(&self, _pid: u32) -> Option<u32> {
        None
    }
}

/// The folder a process is in.
#[cfg(not(target_os = "linux"))]
pub fn folder(_pid: u32) -> Option<std::path::PathBuf> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_seen_with_its_parent_and_start() {
        let own = std::process::id();
        assert!(current_user().is_some());
        assert!(Processes.started(own).is_some());
        assert_eq!(Processes.parent(own), Some(std::os::unix::process::parent_id()));
        assert_eq!(super::folder(own), std::env::current_dir().ok());
    }
}
