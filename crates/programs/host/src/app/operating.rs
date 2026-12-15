//! Operations of panes, that their kinds declare (`operations` of
//! `panels/<kind>.toml`) and other programs call through OPCP: the host
//! passes each to its pane, which says how it went.

use super::App;
use crate::panel_process::{Operated, WaitingOperation};
use panel_protocol::ToPanel;
use serde_json::{Map, Value};
use tokio::sync::oneshot;
use workbench::open::PaneKey;

impl App {
    /// The pane for `operation`: the one named, if its kind does it, or
    /// else, of those whose kind does it in the workspace with the focus,
    /// the one that had the focus last.
    fn operating_pane(&self, operation: &str, pane: Option<String>) -> Result<PaneKey, String> {
        let kinds = self.panels.kinds();
        let does =
            |key: PaneKey| self.workbench.pane(key).is_some_and(|identity| kinds.does(&identity.kind, operation));
        if let Some(name) = pane {
            let key = self.workbench.resolve(&name, None)?;
            return match does(key) {
                true => Ok(key),
                false => Err(format!("the pane {name} does not do {operation}")),
            };
        }
        let workspace = self.workbench.focused_pane().and_then(|key| self.workbench.locate(key));
        self.workbench
            .panes()
            .map(|(key, _)| key)
            .filter(|&key| workspace.is_some() && self.workbench.locate(key) == workspace && does(key))
            .max_by_key(|&key| self.panels.get(key).and_then(|process| process.focused_at))
            .ok_or_else(|| format!("no pane of this workspace does {operation}"))
    }

    /// Asks a pane to do `operation` with `input`; it answers with
    /// [`App::pane_operated`].
    pub(super) fn operate_pane(
        &mut self,
        operation: String,
        pane: Option<String>,
        input: Value,
        reply: oneshot::Sender<Operated>,
    ) {
        let key = match self.operating_pane(&operation, pane) {
            Ok(key) => key,
            Err(error) => {
                let _ = reply.send(Err(error));
                return;
            }
        };
        let address = self.workbench.address_of(key).unwrap_or_else(|| key.to_string());
        let Some(process) = self.panels.get_mut(key).filter(|process| process.connection.is_some()) else {
            let _ = reply.send(Err(format!("the pane {address} is not running")));
            return;
        };
        process.asked += 1;
        let request = process.asked;
        process.waiting_operations.insert(request, WaitingOperation { pane: address, reply });
        self.panels.send_to(key, &ToPanel::Operate { request, operation, input });
    }

    /// The pane of `key` says how the operation of `request` went.
    pub(super) fn pane_operated(
        &mut self,
        key: PaneKey,
        request: u64,
        result: Option<Map<String, Value>>,
        error: Option<String>,
    ) {
        let Some(process) = self.panels.get_mut(key) else { return };
        let Some(waiting) = process.waiting_operations.remove(&request) else { return };
        let operated = match (result, error) {
            (_, Some(error)) => Err(error),
            (result, None) => Ok((waiting.pane, result.unwrap_or_default())),
        };
        let _ = waiting.reply.send(operated);
    }
}
