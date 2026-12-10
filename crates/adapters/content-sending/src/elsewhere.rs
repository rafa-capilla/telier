//! Where OPCP has no adapter yet: nothing is known of a file, so that nothing
//! is dragged, and nothing is sent.

use std::path::Path;

pub fn media_type(_path: &Path) -> Option<String> {
    None
}

pub fn deliver(_path: &Path, _media_type: &str, _target: &str) -> Result<(), String> {
    Err("OPCP has no adapter for this system yet".into())
}
