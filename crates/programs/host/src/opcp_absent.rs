//! Telier without OPCP, for the systems where the library of OPCP has no
//! adapter yet: nothing is published, and the rest works the same.

use std::io;
use std::path::PathBuf;
use tokio::runtime::Handle;

use crate::kinds::Kinds;
pub use crate::opcp_request::Request;

pub fn manifest(_kinds: &Kinds) -> io::Result<serde_json::Value> {
    Err(absent())
}

fn absent() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "OPCP has no adapter for this system yet")
}

pub struct Published;

impl Published {
    pub fn start(
        _runtime: Handle,
        _ask: impl Fn(Request) -> bool + Send + Sync + 'static,
        _received: PathBuf,
        _kinds: &Kinds,
    ) -> io::Result<Self> {
        Err(absent())
    }

    pub fn parent_variable(&self) -> (&'static str, PathBuf) {
        ("OPCP_PARENT", PathBuf::new())
    }
}
