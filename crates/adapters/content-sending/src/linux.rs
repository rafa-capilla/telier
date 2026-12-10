//! Through OPCP.

use opcp_desktop::core::{Content, Deliver, Location, MediaType, TargetId};
use opcp_desktop::{file_uri, media_type_of, Desktop};
use std::path::Path;

/// The media type of the file at `path`, by its name and contents; none, if
/// it is not a file that can be read.
pub fn media_type(path: &Path) -> Option<String> {
    // Only a file: reading a pipe would wait for who writes in it.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    Some(media_type_of(path, Desktop::default().hierarchy()).ok()?.to_string())
}

/// Delivers the file at `path` to the target `target`, and waits for the
/// answer.
pub fn deliver(path: &Path, media_type: &str, target: &str) -> Result<(), String> {
    let desktop = Desktop::default();
    let parent = desktop.parent().ok_or("OPCP_PARENT names no instance")?;
    let target = TargetId::new(target).map_err(|error| error.to_string())?;
    let media_type = MediaType::parse(media_type).map_err(|error| error.to_string())?;
    let location = Location::new(file_uri(path).ok_or("it is not there")?).map_err(|error| error.to_string())?;
    let content = Content::new(media_type, Some(location), None).map_err(|error| error.to_string())?;
    let request = Deliver::new(vec![content]).map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let runtime = runtime.map_err(|error| error.to_string())?;
    let sent = runtime.block_on(desktop.deliver(&parent.destination().with_target(target), request, false));
    sent.map(drop).map_err(|error| format!("{error:?}"))
}
