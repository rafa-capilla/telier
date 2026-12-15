//! The panels as processes: the workbench's [`PanelProcesses`], with each
//! panel's process, connection and buffer.

use crate::connections::{ConnectionId, Connections};
use crate::foreground;
use crate::kinds::Kinds;
use crate::panel_process::{file_title, PanelProcess};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use workbench::open::PaneKey;
use workbench::ports::{PaneLaunch, PanelProcesses};

pub struct PanelRegistry {
    processes: BTreeMap<PaneKey, PanelProcess>,
    pub connections: Connections,
    kinds: Kinds,
    /// Where the buffers go.
    runtime_folder: PathBuf,
    /// What every panel gets in its environment.
    environment: Vec<(String, OsString)>,
}

impl PanelRegistry {
    pub fn new(
        connections: Connections,
        kinds: Kinds,
        runtime_folder: PathBuf,
        environment: Vec<(String, OsString)>,
    ) -> Self {
        Self { processes: BTreeMap::new(), connections, kinds, runtime_folder, environment }
    }

    pub fn kinds(&self) -> &Kinds {
        &self.kinds
    }

    pub fn get(&self, key: PaneKey) -> Option<&PanelProcess> {
        self.processes.get(&key)
    }

    pub fn get_mut(&mut self, key: PaneKey) -> Option<&mut PanelProcess> {
        self.processes.get_mut(&key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (PaneKey, &PanelProcess)> {
        self.processes.iter().map(|(key, process)| (*key, process))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (PaneKey, &mut PanelProcess)> {
        self.processes.iter_mut().map(|(key, process)| (*key, process))
    }

    /// The pane whose panel talks through `connection`.
    pub fn key_of_connection(&self, connection: ConnectionId) -> Option<PaneKey> {
        self.processes.iter().find(|(_, process)| process.connection == Some(connection)).map(|(key, _)| *key)
    }

    /// The panes whose panel ended without saying hello.
    pub fn ended_before_hello(&mut self) -> Vec<PaneKey> {
        let silent = self.processes.iter_mut().filter(|(_, process)| process.connection.is_none());
        silent.filter_map(|(key, process)| process.has_exited().then_some(*key)).collect()
    }

    /// Whether a panel has yet to say hello.
    pub fn awaiting_hello(&self) -> bool {
        self.processes.values().any(|process| process.connection.is_none())
    }

    /// Sends `message` to the panel of `key`, if it has said hello.
    pub fn send_to(&mut self, key: PaneKey, message: &panel_protocol::ToPanel) {
        let Some(process) = self.processes.get_mut(&key) else { return };
        if foreground::asks_something(message) {
            process.process_id().into_iter().for_each(foreground::allow);
        }
        if let Some(connection) = process.connection {
            self.connections.send(connection, message);
        }
    }

    /// Stops every panel.
    pub fn stop_all(&mut self) {
        for process in self.processes.values_mut() {
            process.stop();
        }
    }
}

impl PanelProcesses for PanelRegistry {
    fn kind_names(&self) -> Vec<String> {
        self.kinds.names()
    }

    fn launch(&mut self, key: PaneKey, launch: PaneLaunch<'_>) -> Result<(), String> {
        let mut command =
            self.kinds.command(launch.kind).ok_or_else(|| format!("unknown panel kind '{}'", launch.kind))?;
        let program = command.get_program().to_string_lossy().into_owned();
        command.args(launch.arguments).env("TELIER_PANE", key.to_string());
        command.envs(self.environment.iter().map(|(name, value)| (name, value)));
        let folder = launch.folder.map(PathBuf::from);
        let title = launch.arguments.first().map_or_else(|| launch.kind.to_string(), |argument| file_title(argument));
        let buffer_path = self.runtime_folder.join(format!("telier-{}-{key}.buf", std::process::id()));
        let process = PanelProcess::spawn(launch.name, title, command, folder, buffer_path)
            .map_err(|error| format!("cannot launch {program}: {error}"))?;
        self.processes.insert(key, process);
        Ok(())
    }

    fn stop(&mut self, key: PaneKey) {
        let Some(mut process) = self.processes.remove(&key) else { return };
        process.stop();
        for (connection, request_id) in std::mem::take(&mut process.waiting_requests) {
            let error = format!("the pane '{}' closed before it started", process.name);
            self.connections.reply(connection, &request_id, Err(error));
        }
        for read in std::mem::take(&mut process.waiting_reads).into_values() {
            let error = format!("the pane '{}' closed before it gave what it shows", process.name);
            read.reader.answer(&self.connections, Err(error));
        }
        for operation in std::mem::take(&mut process.waiting_operations).into_values() {
            let _ = operation.reply.send(Err(format!("the pane '{}' closed before it did it", process.name)));
        }
        if let Some(connection) = process.connection {
            self.connections.forget(connection);
        }
    }
}
