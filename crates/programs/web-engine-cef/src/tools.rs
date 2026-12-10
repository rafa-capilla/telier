//! The developer tools of a page: a page of Chromium's own, that speaks to
//! the other through this process. They expect a WebSocket; the one they
//! find (`tools_page`) ends here, so no port is open.

use crate::page::Page;
use crate::tools_page;
use cef::*;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, Weak};

/// The number of what is asked here, which the tools never get to.
const OWN: u64 = 2_000_000_011;

/// What the tools of a page are tied to it with.
pub struct Tie {
    pub target: Weak<Page>,
    pub tools: Weak<Page>,
    /// What to show in them, when they are ready.
    point: Mutex<Option<(i32, i32)>>,
    registration: Mutex<Option<Registration>>,
}

impl Tie {
    /// Listens to `target`, for `tools`, which show what is at a point.
    pub fn new(target: &Arc<Page>, tools: &Arc<Page>, point: (i32, i32)) -> Option<Arc<Self>> {
        let host = target.host()?;
        let tie = Arc::new(Self {
            target: Arc::downgrade(target),
            tools: Arc::downgrade(tools),
            point: Mutex::new(Some(point)),
            registration: Mutex::default(),
        });
        let registration = host.add_dev_tools_message_observer(Some(&mut Heard::new(Arc::downgrade(&tie))))?;
        if let Ok(mut kept) = tie.registration.lock() {
            *kept = Some(registration);
        }
        Some(tie)
    }

    /// Stops listening.
    pub fn untie(&self) {
        let registration = self.registration.lock().ok().and_then(|mut kept| kept.take());
        drop(registration);
    }

    /// What the tools say.
    pub fn say(&self, message: &str) {
        let Some(host) = self.target.upgrade().and_then(|target| target.host()) else { return };
        host.send_dev_tools_message(Some(message.as_bytes()));
        // They can be told to show something once they know the document.
        if message.contains("\"Overlay.enable\"") {
            self.show_waiting();
        }
    }

    /// Shows what is at a point of the page.
    pub fn show(&self, point: (i32, i32)) {
        if let Ok(mut kept) = self.point.lock() {
            *kept = Some(point);
        }
        self.show_waiting();
    }

    fn show_waiting(&self) {
        let point = self.point.lock().ok().and_then(|mut kept| kept.take());
        let host = self.target.upgrade().and_then(|target| target.host());
        if let (Some((x, y)), Some(host)) = (point, host) {
            let ask = json!({"id": OWN, "method": "DOM.getNodeForLocation", "params": {"x": x, "y": y}});
            host.send_dev_tools_message(Some(ask.to_string().as_bytes()));
        }
    }

    /// What the page answers, or tells.
    fn heard(&self, message: &str) {
        let Some(tools) = self.tools.upgrade() else { return };
        match answered_here(message) {
            None => tools_page::give(&tools, message),
            Some(None) => {}
            Some(Some(node)) => {
                let shown = json!({"method": "Overlay.inspectNodeRequested", "params": {"backendNodeId": node}});
                tools_page::give(&tools, &shown.to_string());
            }
        }
    }
}

/// Whether it answers what was asked here; and then, the node it gives.
fn answered_here(message: &str) -> Option<Option<u64>> {
    if !message.starts_with(&format!("{{\"id\":{OWN},")) {
        return None;
    }
    let value: Value = serde_json::from_str(message).unwrap_or_default();
    Some(value["result"]["backendNodeId"].as_u64())
}

wrap_dev_tools_message_observer! {
    struct Heard {
        tie: Weak<Tie>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_message(
            &self,
            _browser: Option<&mut Browser>,
            message: Option<&[u8]>,
        ) -> ::std::os::raw::c_int {
            if let (Some(tie), Some(message)) = (self.tie.upgrade(), message) {
                tie.heard(&String::from_utf8_lossy(message));
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_here_does_not_reach_the_tools() {
        assert_eq!(answered_here(r#"{"id":1,"result":{}}"#), None);
        assert_eq!(answered_here(r#"{"method":"DOM.updated"}"#), None);
        assert_eq!(answered_here(&format!(r#"{{"id":{OWN},"result":{{"backendNodeId":7}}}}"#)), Some(Some(7)));
        assert_eq!(answered_here(&format!(r#"{{"id":{OWN},"error":{{}}}}"#)), Some(None));
    }
}
