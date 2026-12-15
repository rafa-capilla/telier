//! The protocol between the host and its panels (and the `telier` CLI):
//! JSON-RPC 2.0, one message per line, over a local socket. Almost every
//! message is a notification; requests (with an `id`) get a reply.
//!
//! Each direction is one enum, so that both ends agree on the messages:
//! [`ToHost`] (panels and the CLI to the host) and [`ToPanel`] (the host to
//! a panel). On the wire, the variant is the `method` and its fields are the
//! `params`.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

mod input;
mod json_rpc;
mod messages;
mod replies;
mod shortcuts;
#[cfg(test)]
mod tests;

pub use input::{Clipboard, Copied, KeyInput, MouseAction, MouseButton, MouseInput, ScrollInput, TextArea};
pub use json_rpc::{decode, decode_reply, reply, request, send, Incoming};
pub use messages::{
    ChoiceKind, Edge, IconLines, Loss, OpenAt, OpenChoice, PanePreview, SavedChoice, SavedWorkspace, SettingsChange,
    Spot, ToHost, ToPanel, WindowSettings, WorkspacePreview, MAX_STATE, VERSION,
};
pub use replies::{KindList, Opened, PaneInfo, PaneList, Saved, WorkspaceInfo, WorkspaceList};
pub use shortcuts::{KeyChord, Shortcut, ShortcutChange};
