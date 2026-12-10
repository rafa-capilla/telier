//! What the system sends to stop the host, and the only module that knows
//! it: on Unix, SIGTERM, SIGINT or SIGHUP; elsewhere, Ctrl+C. The host
//! exits as when the window closes, which removes the sockets and the
//! buffers.

use crate::app::UserEvent;
use winit::event_loop::EventLoopProxy;

/// Asks the window loop to quit when the system says to stop.
pub fn watch(tokio: &tokio::runtime::Runtime, proxy: EventLoopProxy<UserEvent>) {
    tokio.spawn(async move {
        if stopped().await {
            let _ = proxy.send_event(UserEvent::Quit);
        }
    });
}

/// Waits for a signal to stop; false when they cannot be watched.
#[cfg(unix)]
async fn stopped() -> bool {
    use tokio::signal::unix::{signal, SignalKind};
    let (Ok(mut terminate), Ok(mut interrupt), Ok(mut hang_up)) =
        (signal(SignalKind::terminate()), signal(SignalKind::interrupt()), signal(SignalKind::hangup()))
    else {
        return false;
    };
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
        _ = hang_up.recv() => {}
    }
    true
}

/// Waits for a signal to stop; false when they cannot be watched.
#[cfg(not(unix))]
async fn stopped() -> bool {
    tokio::signal::ctrl_c().await.is_ok()
}
