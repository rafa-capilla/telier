//! The engine of the web panes: Chromium as a library (CEF), with no window.
//! It has the pages of every pane that uses a profile, and speaks to them
//! through a socket (`web-engine-protocol`). Its processes are this same
//! program.
//!
//! `telier-web-cef PROFILE SOCKET [switches of Chromium]`

mod asking;
mod asking_files;
mod handlers;
mod input;
mod keeping;
mod page;
mod panes;
mod picture;
mod pointer;
mod selection;
mod tasks;
mod tools;
mod tools_page;
#[cfg(windows)]
mod windows_entry;

use cef::args::Args;
use cef::*;
use local_sockets::Listener;
use panes::Panes;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long it waits for an earlier one of the profile to end.
const LOCK_WAIT: Duration = Duration::from_secs(8);

/// Those of this system. On Linux, no screen, which is not the browser's own
/// headless mode; with it, WebGL has to be told how.
const SWITCHES: &[(&str, &str)] = if cfg!(target_os = "linux") {
    &[("ozone-platform", "headless"), ("use-angle", "vulkan"), ("password-store", "basic")]
} else {
    &[]
};

wrap_app! {
    struct Engine {
        start: Option<Start>,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let is_first = process_type.is_none_or(|kind| kind.to_string().is_empty());
            if let Some(command_line) = command_line.filter(|_| is_first) {
                // Those that the system puts in every browser (Plasma's, which
                // launches a program that falls with no screen).
                command_line.append_switch(Some(&"disable-extensions".into()));
                // What does not load is asked for again by who wants it.
                command_line.append_switch(Some(&"disable-auto-reload".into()));
                for (switch, value) in SWITCHES {
                    if command_line.has_switch(Some(&(*switch).into())) == 0 {
                        command_line.append_switch_with_value(Some(&(*switch).into()), Some(&(*value).into()));
                    }
                }
            }
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(selection::PageProcess::new())
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            self.start.clone().map(EngineProcess::new)
        }
    }
}

/// What it does when CEF is ready.
#[derive(Clone)]
struct Start {
    panes: Panes,
    address: PathBuf,
}

wrap_browser_process_handler! {
    struct EngineProcess {
        start: Start,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            match Listener::bind(&self.start.address) {
                Ok(listener) => self.start.panes.serve(listener),
                Err(error) => {
                    eprintln!("telier-web-cef: {error}");
                    self.start.panes.end();
                }
            }
        }
    }
}

/// Runs the engine, or one of its processes, and returns how it ended. The
/// `sandbox` is what the program that CEF brings for Windows gives; null
/// elsewhere.
pub fn run(sandbox: *mut u8) -> anyhow::Result<i32> {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let arguments = Args::new();
    let mut words = std::env::args().skip(1).filter(|word| !word.starts_with("--"));
    let is_helper = std::env::args().any(|word| word.starts_with("--type="));
    let start = match (is_helper, words.next(), words.next()) {
        (true, ..) => None,
        (false, Some(profile), Some(address)) => Some((PathBuf::from(profile), PathBuf::from(address))),
        _ => anyhow::bail!("telier-web-cef PROFILE SOCKET"),
    };
    let ready = start.as_ref().map(|(profile, address)| Start {
        panes: Panes::new(profile.with_file_name("downloads")),
        address: address.clone(),
    });
    let mut engine = Engine::new(ready);
    let code = execute_process(Some(arguments.as_main_args()), Some(&mut engine), sandbox);
    if code >= 0 {
        return Ok(code);
    }
    let Some((profile, address)) = start else { anyhow::bail!("a helper that is of no kind") };
    serve(&arguments, &mut engine, sandbox, &profile, &address)?;
    Ok(0)
}

fn serve(arguments: &Args, engine: &mut App, sandbox: *mut u8, profile: &Path, address: &Path) -> anyhow::Result<()> {
    system_folders::make_private_folder(profile)?;
    let Some(_lock) = lock(profile)? else { return Ok(()) };
    prepare_downloads(&profile.with_file_name("downloads"))?;
    let folder = cef_folder()?;
    let text = |path: &Path| CefString::from(path.to_string_lossy().as_ref());
    let settings = Settings {
        windowless_rendering_enabled: 1,
        // It is whoever uses the profile that signs out.
        persist_session_cookies: 1,
        root_cache_path: text(profile),
        cache_path: text(profile),
        resources_dir_path: text(&folder),
        locales_dir_path: text(&folder.join("locales")),
        log_severity: LogSeverity::DISABLE,
        ..Settings::default()
    };
    let started = initialize(Some(arguments.as_main_args()), Some(&settings), Some(engine), sandbox);
    anyhow::ensure!(started == 1, "CEF does not start");
    run_message_loop();
    local_sockets::release(address);
    shutdown();
    Ok(())
}

/// Where CEF is: who launches this says so, as the library itself is found
/// there.
fn cef_folder() -> anyhow::Result<PathBuf> {
    let folder = std::env::var_os("TELIER_CEF").map(PathBuf::from);
    folder.ok_or_else(|| anyhow::anyhow!("TELIER_CEF does not say where CEF is"))
}

/// The folder of what is being downloaded, empty: what is there was left
/// half done, by one that is no more.
fn prepare_downloads(folder: &Path) -> std::io::Result<()> {
    system_folders::make_private_folder(folder)?;
    for entry in std::fs::read_dir(folder)? {
        if let Err(error) = std::fs::remove_file(entry?.path()) {
            eprintln!("telier-web-cef: cannot remove what was left of a download: {error}");
        }
    }
    Ok(())
}

/// The lock of the profile, kept for as long as it runs.
fn lock(profile: &Path) -> std::io::Result<Option<std::fs::File>> {
    let file = std::fs::File::create(profile.join("telier.lock"))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(_) if start.elapsed() < LOCK_WAIT => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return Ok(None),
        }
    }
}
