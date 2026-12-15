//! What reaches the host from the panels and the CLI (the panel protocol)
//! and from OPCP.

use super::App;
use crate::commands::{Answers, Closing};
use crate::connections::ConnectionId;
use crate::opcp::Request;
use crate::panel_process::Reader;
use crate::placement::{edge_of, placement_of, Placement};
use crate::window_chrome::ShownPane;
use base64::prelude::{Engine, BASE64_STANDARD};
use panel_protocol::{
    Clipboard, Copied, Incoming, KindList, OpenAt, Opened, PaneInfo, PaneList, Saved, ToHost, ToPanel, WorkspaceInfo,
    WorkspaceList,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use winit::event_loop::ActiveEventLoop;
use workbench::arranging::{Arrival, SavedIn, Target};
use workbench::commands::{Command as WorkbenchCommand, PaneCommand};
use workbench::open::{PaneKey, WorkspacePlace};
use workbench::opening::{NewPane, PanePlace};
use workbench_files::FileKind;

fn to_json(value: impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

impl App {
    /// The workspace a connection works from: that of its pane, or of the
    /// pane the CLI runs in.
    fn caller_place(&self, connection: ConnectionId) -> Option<WorkspacePlace> {
        let key = self.panels.key_of_connection(connection).or_else(|| self.callers.get(&connection).copied())?;
        self.workbench.locate(key)
    }

    /// The pane at `address`, as `connection` reads it.
    pub(super) fn pane_named(&self, address: &str, connection: ConnectionId) -> Result<PaneKey, String> {
        self.workbench.resolve(address, self.caller_place(connection))
    }

    /// The panes as the outside sees them: each group and workspace in
    /// order, and its panes in reading order.
    fn pane_infos(&self) -> Vec<PaneInfo> {
        self.workbench
            .pane_shares()
            .into_iter()
            .filter_map(|share| {
                let identity = self.workbench.pane(share.key)?;
                let process = self.panels.get(share.key)?;
                Some(PaneInfo {
                    pane: identity.name.clone(),
                    address: self.workbench.address_of(share.key).unwrap_or_default(),
                    kind: identity.kind.clone(),
                    title: process.title.clone(),
                    accepts: process.accepts.clone(),
                    gives: process.gives.clone(),
                    width: share.width,
                    height: share.height,
                    workspace: share.workspace,
                })
            })
            .collect()
    }

    /// The panes and the one with the focus.
    fn pane_list(&self) -> PaneList {
        let focus = self.workbench.focused_pane().and_then(|key| self.workbench.address_of(key));
        PaneList { panes: self.pane_infos(), focus }
    }

    fn workspace_list(&self) -> WorkspaceList {
        let group = self.workbench.front_group();
        WorkspaceList {
            project: group.and_then(|group| group.project.as_ref()).map(|project| project.name.clone()),
            workspaces: group.map_or_else(Vec::new, |group| {
                group
                    .workspaces
                    .iter()
                    .enumerate()
                    .map(|(index, workspace)| WorkspaceInfo {
                        name: workspace.name.clone(),
                        active: index == group.front,
                        panes: workspace
                            .tiling
                            .leaves()
                            .iter()
                            .filter_map(|key| Some(self.workbench.pane(*key)?.name.clone()))
                            .collect(),
                    })
                    .collect()
            }),
        }
    }

    /// Saves a workspace, by one of its panes or the one in front.
    fn save_workspace(
        &mut self,
        name: Option<&str>,
        pane: Option<&str>,
        connection: ConnectionId,
    ) -> Result<Value, String> {
        let place = match (pane, self.caller_place(connection)) {
            (Some(pane), _) => {
                self.workbench.locate(self.pane_named(pane, connection)?).ok_or("the pane is in no workspace")?
            }
            (None, Some(place)) => place,
            (None, None) => {
                let group = self.workbench.front_group().ok_or("no workspace")?;
                (self.workbench.front_group_index(), group.front)
            }
        };
        let saved_in = self.change(|workbench, ports| workbench.save_workspace(place, name, ports))?;
        let path = match saved_in {
            SavedIn::Project(project) => FileKind::Project.path(&project)?,
            SavedIn::LooseWorkspace(file) => FileKind::Workspace.path(&file)?,
        };
        self.autosave.write_now(&self.workbench);
        self.refresh();
        to_json(Saved { path: path.to_string_lossy().into_owned() })
    }

    /// Commands to the host. `None` for the messages that are not commands.
    fn command(
        &mut self,
        message: &ToHost,
        connection: ConnectionId,
        event_loop: &ActiveEventLoop,
    ) -> Option<Result<Value, String>> {
        Some(match message {
            ToHost::Close { pane } => self.pane_named(pane, connection).and_then(|key| {
                let closing = Closing::Workbench(WorkbenchCommand::Pane(PaneCommand::Close(key)));
                let lost = self.lost_by(&closing);
                if !lost.is_empty() {
                    let asked = self.ask_before_closing(closing, Answers::default(), &lost);
                    return Err(format!("{asked}: the window asks what to do"));
                }
                self.close_pane(key, event_loop);
                Ok(json!({}))
            }),
            ToHost::Kinds {} => to_json(KindList { kinds: self.panels.kinds().names() }),
            ToHost::List {} => to_json(self.pane_list()),
            ToHost::Move { pane, target, edge } => (|| {
                let (key, target) = (self.pane_named(pane, connection)?, self.pane_named(target, connection)?);
                let arrival = edge.map_or(Arrival::Swap, |edge| Arrival::Beside(edge_of(edge)));
                self.change(|workbench, ports| workbench.move_pane(key, Target::Pane(target), arrival, ports))?;
                self.refresh();
                Ok(json!({}))
            })(),
            ToHost::WorkspaceSave { name, pane } => self.save_workspace(name.as_deref(), pane.as_deref(), connection),
            ToHost::WorkspaceOpen { name } => self.open_saved_workspace(name, None).map(|()| json!({})),
            ToHost::WorkspaceNew {} => {
                let created = self.change(|workbench, ports| workbench.new_loose_workspace(ports));
                self.refresh();
                created.map(|()| json!({}))
            }
            ToHost::WorkspaceList {} => to_json(self.workspace_list()),
            ToHost::ProjectOpen { name, workspace } => workbench_files::load_project(name).and_then(|mut project| {
                if workspace.is_some() {
                    project.active = workspace.clone();
                }
                self.open_project(project)?;
                Ok(json!({}))
            }),
            _ => return None,
        })
    }

    /// Opens a pane as asked; the reply waits for the panel's hello.
    fn open_requested_pane(
        &mut self,
        connection: ConnectionId,
        request_id: Option<Value>,
        new_pane: NewPane<'_>,
        at: Option<&OpenAt>,
    ) {
        let placement = placement_of(at, |pane| {
            let key = self.pane_named(pane, connection)?;
            // Beside or over a pane of another workspace: that one comes to
            // the front.
            let (group, workspace) = self.workbench.locate(key).ok_or("the pane is in no workspace")?;
            self.switch_group(group);
            self.switch_workspace(workspace);
            Ok(key)
        });
        match (placement.and_then(|placement| self.open_pane(new_pane, placement)), request_id) {
            (Ok(key), Some(request_id)) => match self.panels.get_mut(key) {
                // One already open, as the settings: it is there now.
                Some(process) if process.connection.is_some() => {
                    let address = self.workbench.address_of(key).unwrap_or_else(|| key.to_string());
                    self.panels.connections.reply(connection, &request_id, to_json(Opened { pane: address }));
                }
                Some(process) => process.waiting_requests.push((connection, request_id)),
                None => {}
            },
            (Ok(_), None) => {}
            (Err(error), Some(request_id)) => self.panels.connections.reply(connection, &request_id, Err(error)),
            (Err(error), None) => eprintln!("telier: {error}"),
        }
    }

    /// A panel says hello: it is connected, its requests get their answer
    /// and it gets its slot and what waited for it.
    fn panel_said_hello(&mut self, connection: ConnectionId, pane: String, accepts: Vec<String>, gives: Vec<String>) {
        let Some(key) = pane.parse().ok().filter(|&key| self.workbench.pane(key).is_some()) else { return };
        let Some(process) = self.panels.get_mut(key) else { return };
        if process.connection.is_some() {
            eprintln!("telier: a second connection says it is pane '{pane}': ignored");
            return;
        }
        process.connection = Some(connection);
        process.accepts = accepts;
        process.gives = gives;
        self.restore_pane(key, connection);
        let Some(process) = self.panels.get_mut(key) else { return };
        let waiting = std::mem::take(&mut process.waiting_requests);
        let pending = std::mem::take(&mut process.pending_messages);
        for (requester, request_id) in waiting {
            let address = self.workbench.address_of(key).unwrap_or_else(|| pane.clone());
            self.panels.connections.reply(requester, &request_id, to_json(Opened { pane: address }));
        }
        if let Some(pane) = self.slot_of(key) {
            self.configure_pane(&pane);
        }
        self.send_focus();
        self.end_waiting_drags(key);
        for message in pending {
            self.panels.connections.send(connection, &message);
        }
    }

    /// Where a pane goes: shown, or in a workspace that is not, so that it
    /// can draw before it is.
    fn slot_of(&self, key: PaneKey) -> Option<ShownPane> {
        if let Some(pane) = self.chrome.pane(key) {
            return Some(*pane);
        }
        if let Some(separate) = self.separate_window(key) {
            return Some(separate.slot());
        }
        let workspace = self.workbench.workspace_at(self.workbench.locate(key)?)?;
        let (area, bar_height) = (self.chrome.parts.pane_area, self.chrome.bar_height());
        if let Some(float) = workspace.floating(key) {
            return Some(ShownPane {
                key,
                rect: float.frame.rect_in(area),
                bar_height,
                floating: true,
                has_menu: true,
                separate: false,
                controls: self.chrome.controls.get(&key).copied().unwrap_or(0),
                controls_right: 0,
                pin: None,
            });
        }
        let rects = workspace.tiling.rects(self.chrome.layout_area());
        let rect = rects.into_iter().find(|(leaf, _)| *leaf == key)?.1;
        let controls = self.chrome.controls.get(&key).copied().unwrap_or(0);
        Some(ShownPane {
            key,
            rect,
            bar_height,
            floating: false,
            has_menu: true,
            separate: false,
            controls,
            controls_right: 0,
            pin: None,
        })
    }

    pub(super) fn handle_message(
        &mut self,
        connection: ConnectionId,
        Incoming { id: request_id, message }: Incoming<ToHost>,
        event_loop: &ActiveEventLoop,
    ) {
        if let ToHost::Open { kind, arguments, at, name, working_folder } = &message {
            let new_pane = NewPane { kind, arguments, name: name.as_deref(), folder: working_folder.as_deref() };
            return self.open_requested_pane(connection, request_id, new_pane, at.as_ref());
        }
        if let ToHost::Read { pane, types } = message {
            return self.read_requested_pane(connection, request_id, &pane, types);
        }
        if let Some(result) = self.command(&message, connection, event_loop) {
            match (&request_id, result) {
                (Some(request_id), result) => self.panels.connections.reply(connection, request_id, result),
                (None, Err(error)) => eprintln!("telier: {error}"),
                (None, Ok(_)) => {}
            }
            return;
        }
        let from_pane = self.panels.key_of_connection(connection);
        match message {
            ToHost::Hello { pane, accepts, gives, version } => {
                if version > panel_protocol::VERSION {
                    eprintln!("telier: pane '{pane}' speaks version {version} of the protocol, newer than this host's");
                }
                self.panel_said_hello(connection, pane, accepts, gives)
            }
            ToHost::Given { request, content } => {
                if let Some(key) = from_pane {
                    self.pane_gave(key, request, content);
                }
            }
            ToHost::Operated { request, result, error } => {
                if let Some(key) = from_pane {
                    self.pane_operated(key, request, result, error);
                }
            }
            ToHost::ChoicesGet {} => self.tell_choices(connection),
            ToHost::ChoiceDelete { choice } => self.delete_choice(connection, request_id, &choice),
            ToHost::ChoiceMove { workspace, to } => self.move_choice(connection, request_id, workspace, to.as_deref()),
            ToHost::ProjectOpenFolder { folder } => self.project_folders.find(connection, request_id, folder),
            ToHost::Caller { pane } => {
                if let Ok(key) = pane.parse() {
                    self.callers.insert(connection, key);
                }
            }
            ToHost::SettingsWatch {} => self.watch_settings(connection),
            ToHost::SettingsSet(change) => self.change_settings(change, event_loop),
            ToHost::KeysGrab { grab } => self.grab_keys(connection, grab),
            ToHost::Frame { width, height } => {
                if let Some(process) = from_pane.and_then(|key| self.panels.get_mut(key)) {
                    process.copy_frame(width, height);
                }
                self.panels.connections.send(connection, &ToPanel::FrameDone {});
                self.redraw_pane(from_pane);
            }
            ToHost::Title { title } => {
                if let Some(process) = from_pane.and_then(|key| self.panels.get_mut(key)) {
                    process.title = title;
                }
                self.retitle_separate_window(from_pane);
                self.redraw_pane(from_pane);
            }
            ToHost::Showing { path, media_type } => {
                if let Some(process) = from_pane.and_then(|key| self.panels.get_mut(key)) {
                    process.showing = path.map(|path| (PathBuf::from(path), media_type));
                }
                // What it shows says which controls its bar has.
                let count = |app: &App| from_pane.map(|key| app.controls_of(key).len());
                if count(self) != from_pane.map(|key| self.chrome.controls.get(&key).copied().unwrap_or(0)) {
                    self.lay_out_chrome();
                    self.redraw();
                    self.redraw_pane(from_pane);
                }
            }
            ToHost::Controls { on } => {
                if let Some(process) = from_pane.and_then(|key| self.panels.get_mut(key)) {
                    process.controls_on = on;
                }
                self.redraw_pane(from_pane);
            }
            ToHost::AskClosing { what, losses, tag } => {
                if let Some(key) = from_pane {
                    self.ask_for_panel(key, &what, &losses, tag);
                }
            }
            ToHost::Losing { losses } => {
                if let Some(process) = from_pane.and_then(|key| self.panels.get_mut(key)) {
                    process.losses = losses;
                }
            }
            ToHost::State { state } => {
                if let Some(key) = from_pane {
                    self.keep_state(key, state);
                }
            }
            ToHost::ClipboardSet { content, which } => {
                let copied = self.clipboard.as_mut().map(|clipboard| match content {
                    Copied::Text { text } => clipboard.set(which, &text),
                    Copied::Bytes { media_type, data } => match BASE64_STANDARD.decode(data) {
                        Ok(bytes) => clipboard.set_bytes(which, &media_type, &bytes),
                        Err(error) => Err(format!("the bytes of {media_type} are not base64: {error}")),
                    },
                });
                if let Some(Err(error)) = copied {
                    eprintln!("telier: cannot copy: {error}");
                }
            }
            ToHost::ClipboardGet { which, types } => {
                let content = match self.clipboard.as_mut().map(|clipboard| clipboard.get_any(which, &types)) {
                    Some(Ok(content)) => content,
                    Some(Err(error)) => {
                        eprintln!("telier: cannot paste: {error}");
                        Copied::Text { text: String::new() }
                    }
                    None => Copied::Text { text: String::new() },
                };
                self.panels.connections.send(connection, &ToPanel::Clipboard { content, which });
            }
            ToHost::DragStart { drag, media_type } => {
                if let Some(from) = from_pane {
                    self.start_carrying(from, drag, &media_type, event_loop);
                }
            }
            ToHost::ContentOpen { path, media_type, new_tab } => {
                // Asked by a gesture: what shows it gets the focus.
                if let Some(from) = from_pane {
                    match self.open_content(Some(from), path, &media_type, new_tab) {
                        Ok(key) => self.run(PaneCommand::Focus(key), event_loop),
                        Err(error) => eprintln!("telier: {error}"),
                    }
                }
            }
            ToHost::TextInput { area } => {
                if let Some(key) = from_pane {
                    match area {
                        Some(area) => drop(self.text_areas.insert(key, area)),
                        None => drop(self.text_areas.remove(&key)),
                    }
                    self.offer_input_method();
                }
            }
            ToHost::Pointer { shape } => {
                if let Some(process) = from_pane.and_then(|key| self.panels.get_mut(key)) {
                    process.pointer = shape.parse().ok();
                }
                // The shape shows at once where the pointer is.
                let window = from_pane.filter(|&key| self.separate_window(key).is_some());
                if let Some((x, y)) = self.pointer_of(window).map(|pointer| pointer.position) {
                    self.pointer_moved(window, x, y, event_loop);
                }
            }
            ToHost::Subscribe { topic } => self.panels.connections.subscribe(topic, connection),
            ToHost::Publish { topic, data } => {
                // Anything that isn't a pane (the CLI) signs as "cli".
                let from = from_pane.and_then(|key| self.workbench.address_of(key)).unwrap_or_else(|| "cli".into());
                let message = ToPanel::Message { topic: topic.clone(), data, from };
                for &subscriber in self.panels.connections.subscribers(&topic) {
                    self.panels.connections.send(subscriber, &message);
                }
            }
            // Done above. Each by its name, so that a new message does not
            // compile until it is done somewhere.
            ToHost::Open { .. }
            | ToHost::Read { .. }
            | ToHost::Close { .. }
            | ToHost::List {}
            | ToHost::Kinds {}
            | ToHost::Move { .. }
            | ToHost::WorkspaceSave { .. }
            | ToHost::WorkspaceOpen { .. }
            | ToHost::WorkspaceList {}
            | ToHost::WorkspaceNew {}
            | ToHost::ProjectOpen { .. } => {}
        }
    }

    /// The pane that an OPCP call names, or the one with the focus.
    fn opcp_pane(&self, pane: Option<String>) -> Result<PaneKey, String> {
        match pane {
            Some(name) => self.workbench.resolve(&name, None),
            None => self.workbench.focused_pane().ok_or_else(|| "no pane has the focus".to_string()),
        }
    }

    /// What OPCP asks: show delivered files, list the panes, the actions
    /// of other programs, and the user whether they may.
    pub(super) fn handle_opcp(&mut self, request: Request, event_loop: &ActiveEventLoop) {
        match request {
            Request::Panes { reply } => {
                let _ = reply.send(self.pane_list());
            }
            Request::Open { path, media_type, reply } => {
                let path = path.to_string_lossy().into_owned();
                let shown = self.open_content(None, path, &media_type, false);
                if let Ok(key) = shown {
                    self.run(PaneCommand::Focus(key), event_loop);
                }
                let _ = reply.send(shown.map(|key| self.workbench.address_of(key).unwrap_or_else(|| key.to_string())));
            }
            Request::Read { pane, types, reply } => {
                let key = self.opcp_pane(pane);
                let address = key.as_ref().map_or_else(String::clone, |key| {
                    self.workbench.address_of(*key).unwrap_or_else(|| key.to_string())
                });
                self.read_pane(key, types, Reader::Opcp { pane: address, reply });
            }
            Request::Insert { text, pane, reply } => {
                let inserted = self.opcp_pane(pane).and_then(|key| {
                    let connected = self.panels.get(key).is_some_and(|process| process.connection.is_some());
                    if !connected {
                        return Err(format!("pane {key} is not running"));
                    }
                    self.panels.send_to(
                        key,
                        &ToPanel::Clipboard { content: Copied::Text { text }, which: Clipboard::Clipboard },
                    );
                    Ok(self.workbench.address_of(key).unwrap_or_else(|| key.to_string()))
                });
                let _ = reply.send(inserted);
            }
            Request::Operate { operation, pane, input, reply } => self.operate_pane(operation, pane, input, reply),
            Request::Permit { sender, operation, reply } => self.ask_permission(&sender, &operation, reply),
            Request::Show { pane: None, files, reply } => {
                let mut result = Ok(());
                for file in files {
                    let arguments = [file.path.to_string_lossy().into_owned()];
                    let new_pane = NewPane { arguments: &arguments, ..NewPane::of_kind("text") };
                    if let Err(error) = self.open_pane(new_pane, Placement::Tiled(PanePlace::Column(usize::MAX))) {
                        result = Err(error);
                        break;
                    }
                }
                let _ = reply.send(result);
            }
            Request::Show { pane: Some(name), files, reply } => {
                let key = self
                    .workbench
                    .resolve(&name, None)
                    .ok()
                    .filter(|key| self.panels.get(*key).is_some_and(|process| !process.accepts.is_empty()));
                let result = match (key, files.first()) {
                    (Some(key), Some(file)) => {
                        let path = file.path.to_string_lossy().into_owned();
                        self.deliver(key, path, &file.media_type, false)
                    }
                    (None, _) => Err(format!("pane {name} accepts no content")),
                    (_, None) => Err("nothing to show".to_string()),
                };
                let _ = reply.send(result);
            }
        }
    }
}
