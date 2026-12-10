//! Where there is no window for it yet.

use crate::Request;
use std::path::PathBuf;

pub fn choose(_request: &Request) -> Result<Vec<PathBuf>, String> {
    Err("there is no window for it on this system yet".into())
}

pub fn choose_folder(_title: &str) -> Result<Option<PathBuf>, String> {
    Err("there is no window for it on this system yet".into())
}
