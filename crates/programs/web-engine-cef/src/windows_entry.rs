//! How the program that CEF brings for Windows (`bootstrap.exe`) runs the
//! engine: with the sandbox, a program cannot be the one that links CEF, and
//! is a library that the other loads.

use std::ffi::c_void;

/// What `bootstrap.exe` looks for in the library.
///
/// # Safety
///
/// `sandbox` is what `bootstrap.exe` gives, alive until this returns.
#[no_mangle]
pub unsafe extern "C" fn RunWinMain(
    _instance: *mut c_void,
    _command_line: *mut u16,
    _show: i32,
    sandbox: *mut c_void,
    _version: *mut c_void,
) -> i32 {
    // What falls here must not go on into a program of another language.
    match std::panic::catch_unwind(|| crate::run(sandbox.cast())) {
        Ok(Ok(code)) => code,
        Ok(Err(error)) => {
            eprintln!("telier-web-cef: {error}");
            1
        }
        Err(_) => 1,
    }
}
