//! The pane's connection to its engine.

use crate::launching::launch_engine;
use local_sockets::Connection;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use web_engine_protocol::{line, parse, FromEngine, ToEngine};

/// What is said when there is no CEF to run on.
pub const MISSING: &str = "the engine is not installed";

/// How long the engine has to start. On Windows, the antivirus reads it whole
/// the first time.
const START: Duration = Duration::from_secs(if cfg!(windows) { 90 } else { 20 });

#[derive(Clone)]
pub struct Client(Arc<Mutex<Connection>>);

impl Client {
    /// Connects to the engine of `profile`, launching it if needed. What it
    /// tells arrives through the receiver, which ends with it.
    pub fn connect(profile: &Path) -> Result<(Self, Receiver<FromEngine>), String> {
        let connection = connect_or_launch(profile)?;
        let writer = connection.try_clone().map_err(|error| error.to_string())?;
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            for text in BufReader::new(connection).lines().map_while(Result::ok) {
                match parse(&text) {
                    Some(event) => {
                        if sender.send(event).is_err() {
                            return;
                        }
                    }
                    None => eprintln!("telier-web: the engine says something that is not understood"),
                }
            }
        });
        Ok((Self(Arc::new(Mutex::new(writer))), receiver))
    }

    pub fn send(&self, order: &ToEngine) {
        let mut writer = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // If the engine is gone, it is told apart.
        let _ = writer.write_all(line(order).as_bytes());
    }
}

/// Where the profile that every pane shares keeps its files.
pub fn profile_folder() -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("web").join("cef"))
}

/// Where the engine of the profile in `folder` listens: a name that is the
/// same in every process, short enough for the address of a socket (FNV-1a).
fn engine_address(folder: &Path) -> PathBuf {
    let hash = folder
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    system_folders::runtime_folder().join(format!("telier-web-{hash:016x}.sock"))
}

fn connect_or_launch(profile: &Path) -> Result<Connection, String> {
    let address = engine_address(profile);
    let start = Instant::now();
    let mut engine: Option<std::process::Child> = None;
    let mut running_on: Option<cef_installing::Installed> = None;
    loop {
        if let Ok(connection) = Connection::connect(&address) {
            // Waited for when it ends, so that it does not stay as a zombie.
            if let Some(mut engine) = engine {
                std::thread::spawn(move || engine.wait());
                // It was this one that launched it, so no other runs.
                running_on.iter().for_each(cef_installing::forget_older);
            }
            return Ok(connection);
        }
        match &mut engine {
            None => {
                let cef = cef_installing::usable().ok_or(MISSING)?;
                engine = Some(launch_engine(&cef.folder, profile, &address).map_err(|error| error.to_string())?);
                running_on = Some(cef);
            }
            Some(child) => {
                if let Ok(Some(status)) = child.try_wait() {
                    // A newer one that does not start: the one before does.
                    let failed = running_on.as_ref().filter(|_| !status.success());
                    let has_other = failed.is_some_and(cef_installing::mark_failed);
                    if !status.success() && !has_other {
                        return Err("the engine could not start".into());
                    }
                    engine = None;
                }
            }
        }
        if start.elapsed() > START {
            return Err("the engine takes too long to start".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}
