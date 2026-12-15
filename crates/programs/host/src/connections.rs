//! The connections to the host: each panel's, and the CLI's while it waits
//! for an answer. Reading happens on a thread per connection; writing, from
//! the window loop, through here, without waiting for who reads. Also the
//! bus: which connections listen to which topic.

use local_sockets::{Connection, Keep, Outbox};
use panel_protocol::{MouseAction, ToPanel};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// A connection, by the number it got when it came in.
pub type ConnectionId = u64;

/// How long the last answers have to leave, at the end.
const LAST_WAIT: Duration = Duration::from_millis(200);

/// The writing half of each connection, shared with the thread that
/// accepts them.
#[derive(Clone, Default)]
pub struct ConnectionWriters(Arc<Mutex<HashMap<ConnectionId, Outbox>>>);

impl ConnectionWriters {
    fn all(&self) -> MutexGuard<'_, HashMap<ConnectionId, Outbox>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn add(&self, connection: ConnectionId, writer: Connection) -> std::io::Result<()> {
        self.all().insert(connection, Outbox::new(writer)?);
        Ok(())
    }
}

pub struct Connections {
    writers: ConnectionWriters,
    /// The connections subscribed to each topic of the bus.
    subscriptions: HashMap<String, Vec<ConnectionId>>,
}

/// How a message is kept for a panel that does not read. What the panel is
/// left with when it reads again has to be as things are: its size, its
/// focus, and no button down that is not.
fn keeping(message: &ToPanel) -> Keep {
    match message {
        ToPanel::Configure { .. } => Keep::Latest("configure".into()),
        ToPanel::Focus { .. } => Keep::Latest("focus".into()),
        ToPanel::Settings(_) => Keep::Latest("settings".into()),
        ToPanel::Choices { .. } => Keep::Latest("choices".into()),
        ToPanel::Compose { .. } => Keep::Latest("compose".into()),
        ToPanel::Mouse(mouse) => match mouse.action {
            MouseAction::Move => Keep::Latest("move".into()),
            MouseAction::Press => Keep::UntilFull,
            MouseAction::Release => Keep::Always,
        },
        // A panel waits for one at most before its next frame.
        ToPanel::FrameDone {} => Keep::Latest("frame_done".into()),
        // A drag that started ends.
        ToPanel::DragEnd { .. } => Keep::Always,
        // Once, after its hello.
        ToPanel::Restore { .. } => Keep::Always,
        // A read or an operation waits for its answer.
        ToPanel::Give { .. } | ToPanel::Operate { .. } => Keep::Always,
        ToPanel::Key(_)
        | ToPanel::Scroll(_)
        | ToPanel::Commit { .. }
        | ToPanel::Message { .. }
        | ToPanel::Control { .. }
        | ToPanel::Answered { .. }
        | ToPanel::Clipboard { .. }
        | ToPanel::ChoiceDeleted { .. }
        | ToPanel::ChoiceMoved { .. }
        | ToPanel::FolderTaken { .. }
        | ToPanel::Deliver { .. } => Keep::UntilFull,
    }
}

/// What `write` writes, as a line to send.
fn line(write: impl FnOnce(&mut Vec<u8>) -> std::io::Result<()>) -> Option<String> {
    let mut bytes = Vec::new();
    write(&mut bytes).ok()?;
    String::from_utf8(bytes).ok()
}

impl Connections {
    pub fn new(writers: ConnectionWriters) -> Self {
        Self { writers, subscriptions: HashMap::new() }
    }

    /// Returns whether the message is on its way: not if there is no such
    /// connection, or it has too much waiting to be read.
    pub fn send(&self, connection: ConnectionId, message: &ToPanel) -> bool {
        let writers = self.writers.all();
        let Some(writer) = writers.get(&connection) else { return false };
        line(|bytes| panel_protocol::send(bytes, message)).is_some_and(|line| writer.send(line, keeping(message)))
    }

    /// Answers request `request_id` of `connection`.
    pub fn reply(&self, connection: ConnectionId, request_id: &Value, result: Result<Value, String>) {
        let writers = self.writers.all();
        let reply = line(|bytes| panel_protocol::reply(bytes, request_id, result));
        if let (Some(writer), Some(reply)) = (writers.get(&connection), reply) {
            writer.send(reply, Keep::UntilFull);
        }
    }

    /// Drops a connection and its subscriptions.
    pub fn forget(&mut self, connection: ConnectionId) {
        self.writers.all().remove(&connection);
        for subscribers in self.subscriptions.values_mut() {
            subscribers.retain(|&subscriber| subscriber != connection);
        }
    }

    /// At the end, lets the last answers leave.
    pub fn flush(&self) {
        let deadline = Instant::now() + LAST_WAIT;
        self.writers.all().values().for_each(|writer| writer.flush(deadline));
    }

    pub fn subscribe(&mut self, topic: String, connection: ConnectionId) {
        self.subscriptions.entry(topic).or_default().push(connection);
    }

    pub fn subscribers(&self, topic: &str) -> &[ConnectionId] {
        self.subscriptions.get(topic).map(Vec::as_slice).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use panel_protocol::MouseInput;

    #[test]
    fn what_is_pressed_and_typed_keeps_its_place() {
        let mouse = |action| keeping(&ToPanel::Mouse(MouseInput { action, ..MouseInput::default() }));
        assert_eq!(mouse(MouseAction::Move), Keep::Latest("move".into()));
        assert_eq!(mouse(MouseAction::Press), Keep::UntilFull);
        assert_eq!(mouse(MouseAction::Release), Keep::Always);
        assert_eq!(keeping(&ToPanel::Key(Default::default())), Keep::UntilFull);
        assert_eq!(keeping(&ToPanel::Focus { focused: true }), Keep::Latest("focus".into()));
    }

    #[test]
    fn a_message_is_a_line() {
        let text = line(|bytes| panel_protocol::send(bytes, &ToPanel::FrameDone {})).unwrap();
        assert!(text.ends_with('\n') && text.lines().count() == 1);
    }
}
