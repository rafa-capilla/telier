//! The rules of how the crates of telier may depend on each other, checked
//! by the tests of this crate (`tests/dependencies.rs`), so that
//! `cargo test` fails when one is broken.
//!
//! The core crates do no input or output: no files, window, sockets or
//! processes. Each may only depend on what [`CORE_CRATES`] allows it, so that
//! it stays testable on its own. The rest of the crates are adapters and
//! programs, built around the core ones, and no crate depends on a program.
//! The folder of a crate is its layer: `crates/core`, `crates/adapters` or
//! `crates/programs`.
//! What only exists on some systems stays in the adapters of
//! [`PLATFORM_FILES`] (`tests/platform.rs`).

/// Each core crate and the only crates it may depend on.
pub const CORE_CRATES: &[(&str, &[&str])] = &[
    ("color-theme", &["serde"]),
    ("panel-protocol", &["color-theme", "serde", "serde_json"]),
    ("workbench", &["serde"]),
    ("pixel-canvas", &["color-theme", "fontdue", "png"]),
    ("terminal-core", &["color-theme", "panel-protocol", "pixel-canvas", "fontdue"]),
    ("file-icons", &["color-theme", "pixel-canvas"]),
    ("files-core", &["color-theme", "file-icons", "panel-protocol", "pixel-canvas", "fontdue"]),
    ("history-core", &["color-theme", "panel-protocol", "pixel-canvas", "fontdue"]),
    ("text-core", &["pulldown-cmark", "unicode-width"]),
    ("web-core", &["panel-protocol", "serde", "serde_json"]),
    ("web-engine-protocol", &["serde", "serde_json"]),
];

/// What only exists on some systems: their APIs, variables, paths and
/// commands. It may only appear in [`PLATFORM_FILES`], outside comments.
pub const PLATFORM_MARKERS: &[&str] = &[
    "std::os::unix",
    "std::os::fd",
    "std::os::linux",
    "std::os::windows",
    "signal::unix",
    "platform::wayland",
    "platform::x11",
    "platform::windows",
    "platform::macos",
    "libc::",
    "rustix",
    "smithay_clipboard",
    "\"XDG_",
    "\"HOME\"",
    "\"SHELL\"",
    "/proc/",
    "/bin/",
    "/usr/",
    "fc-match",
    "wl-copy",
    "wl-paste",
    "xclip",
];

/// The adapters that may use what only exists on some systems (relative to
/// `crates/`), each the only one that knows it for its piece, so that
/// another system is another implementation in these files.
pub const PLATFORM_FILES: &[(&str, &str)] = &[
    ("adapters/system-folders/src/lib.rs", "where telier keeps its files"),
    ("adapters/local-sockets/src/lib.rs", "the connections between telier's processes"),
    ("adapters/system-fonts/src/lib.rs", "the fonts of the system"),
    ("programs/host/src/foreground.rs", "who may put a window in front"),
    ("programs/host/src/launching_terminal.rs", "letting go of the terminal it is launched from"),
    ("programs/host/src/consoles.rs", "the consoles of Windows"),
    ("programs/host/src/clipboard.rs", "the clipboards"),
    ("programs/host/src/window_identity.rs", "which application a window belongs to"),
    ("programs/host/src/window_tie.rs", "how a window is attached to the main one"),
    ("programs/host/src/stop_signals.rs", "what the system sends to stop the host"),
    ("programs/host/src/opcp.rs", "telier on OPCP: the user and the handles of a delivery"),
    ("programs/host/src/open_with.rs", "open with another program, on OPCP: the handles of a delivery"),
    ("adapters/folder-watching/src/disk_tests.rs", "making links, to test with the real disk"),
    ("programs/terminal-panel/src/pty.rs", "the PTY"),
    ("programs/terminal-panel/src/shell.rs", "the shell and the programs it finds"),
    ("adapters/shell-integration/src/injection.rs", "how each shell is made to read telier's scripts"),
    ("adapters/program-resume/src/processes.rs", "who runs each process and which one started it"),
    ("adapters/cef-installing/src/folder.rs", "what the library of CEF is called"),
    ("adapters/cef-installing/src/release.rs", "which build of CEF is this system's"),
    ("adapters/file-choosing/src/linux.rs", "the window to choose files, on Linux"),
    ("adapters/file-choosing/src/windows.rs", "the window to choose files, on Windows"),
    ("adapters/system-appearance/src/linux.rs", "whether the desktop asks for dark or light, on Linux"),
    (
        "programs/web-panel/src/launching/unix.rs",
        "finding the engine and launching it, and what opens the rest, on Unix",
    ),
    ("programs/web-panel/src/launching/windows.rs", "the same, on Windows"),
];
