//! The consoles of Windows, and the only module that knows them: the host is
//! a console program, for its CLI, and no console should be seen next to its
//! window. Elsewhere there is nothing to do.

use std::process::Command;

/// Lets go of the console that was opened just for this process, as when it
/// is launched from the desktop. That of a shell is kept.
#[cfg(windows)]
pub fn leave_own() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut processes = [0u32; 2];
    // SAFETY: the list is as long as it is said; freeing the console has no
    // other requirement.
    unsafe {
        if GetConsoleProcessList(processes.as_mut_ptr(), 2) == 1 {
            FreeConsole();
        }
    }
}

#[cfg(not(windows))]
pub fn leave_own() {}

/// `command` will have no console to be seen.
#[cfg(windows)]
pub fn hide(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide(_command: &mut Command) {}
