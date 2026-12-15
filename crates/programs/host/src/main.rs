//! The host and the `telier` CLI. The host is a window of workspaces whose
//! panes are panel processes: it composites what they draw without knowing
//! what they contain.

mod alert;
mod app;
mod autosave;
mod cli;
mod clipboard;
mod commands;
mod connections;
mod consoles;
mod foreground;
mod input;
mod keys;
mod kind_picker;
mod kinds;
mod launching_terminal;
mod media_types;
mod notice;
#[cfg(target_os = "linux")]
mod opcp;
#[cfg(not(target_os = "linux"))]
#[path = "opcp_absent.rs"]
mod opcp;
mod opcp_request;
#[cfg(target_os = "linux")]
mod open_with;
#[cfg(not(target_os = "linux"))]
#[path = "open_with_absent.rs"]
mod open_with;
mod panel_icon;
mod panel_process;
mod panel_processes;
mod placement;
mod project_folders;
mod shortcut_file;
mod stop_signals;
mod window_chrome;
mod window_claims;
mod window_identity;
mod window_layout;
mod window_painting;
mod window_state;
mod window_tie;
mod workshop_falls;

use app::{App, UserEvent};
use connections::ConnectionWriters;
use local_sockets::Listener;
use panel_protocol::ToHost;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Mutex;
use winit::event_loop::{EventLoop, EventLoopProxy};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let start = match cli::start(&arguments) {
        Ok(Some(start)) => start,
        Ok(None) => return cli::run(&arguments[0], &arguments[1..]),
        Err(error) => return Err(error),
    };
    match launching_terminal::let_go(&arguments) {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(error) => eprintln!("telier: staying in the terminal: {error}"),
    }
    consoles::leave_own();
    let runtime = system_folders::runtime_folder();
    let pid = std::process::id();
    let socket_path = local_sockets::window_address(pid);
    let listener = Listener::bind(&socket_path)?;

    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let writers = ConnectionWriters::default();
    serve_panels(listener, writers.clone(), event_loop.create_proxy());

    // Tokio, for OPCP and signals; the window loop stays on this thread.
    let tokio = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    stop_signals::watch(&tokio, event_loop.create_proxy());
    let appearance_proxy = event_loop.create_proxy();
    system_appearance::follow(move |preference| {
        // The loop has ended: nothing to tell.
        let _ = appearance_proxy.send_event(UserEvent::SystemAppearance(preference));
    });

    // OPCP: without it, telier still works, only unreachable from outside.
    let opcp_proxy = Mutex::new(event_loop.create_proxy());
    let received = runtime.join(format!("telier-{pid}-received"));
    let ask = move |request| opcp_proxy.lock().unwrap().send_event(UserEvent::Opcp(request)).is_ok();
    let opcp = opcp::Published::start(tokio.handle().clone(), ask, received)
        .map_err(|error| eprintln!("telier: cannot publish on OPCP: {error}"))
        .ok();

    let open_with_proxy = Mutex::new(event_loop.create_proxy());
    let opener = open_with::Opener::new(tokio.handle().clone(), move |offers| {
        let _ = open_with_proxy.lock().unwrap().send_event(UserEvent::OpenWith(offers));
    });

    let folders_proxy = Mutex::new(event_loop.create_proxy());
    let project_folders = project_folders::ProjectFolders::new(move |found| {
        let _ = folders_proxy.lock().unwrap().send_event(UserEvent::Folder(found));
    });

    let binaries_folder = std::env::current_exe()?.parent().map(PathBuf::from).unwrap_or_default();
    let config = settings::Config::load();
    let kinds = kinds::Kinds::new(&binaries_folder, &config.panels);
    let socket_for_claims = socket_path.clone();
    let mut app = App::new(writers, socket_path, runtime, kinds, opcp, (opener, project_folders), &config);
    app.start(start).map_err(|error| anyhow::anyhow!(error))?;
    // Not to delay the window; what it has open is claimed already.
    std::thread::spawn(move || {
        if let Err(error) = workbench_files::remove_lost_states(&socket_for_claims) {
            eprintln!("telier: {error}");
        }
    });
    let result = event_loop.run_app(&mut app);
    app.cleanup();
    result?;
    app.failure.take().map_or(Ok(()), |failure| Err(anyhow::anyhow!(failure)))
}

/// Each connection (pane or CLI) on its own thread; messages go to the
/// window loop.
fn serve_panels(listener: Listener, writers: ConnectionWriters, proxy: EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        for (id, stream) in (1u64..).zip(listener.incoming()) {
            let Ok(stream) = stream else { continue };
            let Ok(writer) = stream.try_clone() else { continue };
            if let Err(error) = writers.add(id, writer) {
                eprintln!("telier: cannot attend a connection: {error}");
                continue;
            }
            let proxy = proxy.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    match panel_protocol::decode::<ToHost>(&line) {
                        Ok(message) => {
                            if proxy.send_event(UserEvent::Message(id, message)).is_err() {
                                return;
                            }
                        }
                        Err(error) => eprintln!("telier: ignoring a message: {error}"),
                    }
                }
                let _ = proxy.send_event(UserEvent::Disconnected(id));
            });
        }
    });
}
