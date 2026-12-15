//! Reading a pane (`pane.read`, and `read_pane` over OPCP): what its panel
//! gives of what it shows, or else a PNG of its last frame.

use super::App;
use crate::connections::ConnectionId;
use crate::media_types;
use crate::panel_process::{PanelProcess, Reader, WaitingRead};
use base64::prelude::{Engine, BASE64_STANDARD};
use panel_protocol::{Copied, ToPanel};
use serde_json::Value;
use workbench::open::PaneKey;

const PNG: &str = "image/png";

/// The type that `process` gives what it shows in for `types`, the first
/// it gives that they take (the first it gives without them); none if it
/// is not connected.
fn given_type<'process>(process: &'process PanelProcess, types: &[String]) -> Option<&'process str> {
    process.connection?;
    media_types::first_taken(types, process.gives.iter().map(String::as_str))
}

/// The last frame of `process` as a PNG, if `types` take one (any do
/// without them).
fn frame_picture(process: &PanelProcess, types: &[String]) -> Result<Copied, String> {
    if media_types::first_taken(types, [PNG]).is_none() {
        return Err(format!("the pane '{}' gives none of {}", process.name, types.join(", ")));
    }
    let (width, height) = process.frame.ok_or_else(|| format!("the pane '{}' has drawn nothing yet", process.name))?;
    let bytes = pixel_canvas::png(&process.frame_copy, width, height)
        .ok_or_else(|| format!("the frame of the pane '{}' makes no picture", process.name))?;
    Ok(Copied::Bytes { media_type: PNG.to_string(), data: BASE64_STANDARD.encode(bytes) })
}

impl App {
    /// Reads `pane` for a request of `connection`.
    pub(super) fn read_requested_pane(
        &mut self,
        connection: ConnectionId,
        request_id: Option<Value>,
        pane: &str,
        types: Vec<String>,
    ) {
        let Some(request_id) = request_id else { return };
        let key = self.pane_named(pane, connection);
        self.read_pane(key, types, Reader::Request { connection, request_id });
    }

    /// Reads the pane of `key` for `reader`: asks its panel, which answers
    /// with [`App::pane_gave`], or gives its frame now.
    pub(super) fn read_pane(&mut self, key: Result<PaneKey, String>, types: Vec<String>, reader: Reader) {
        let process = key.and_then(|key| {
            let process = self.panels.get_mut(key).ok_or_else(|| format!("the pane {key} is not running"))?;
            Ok((key, process))
        });
        let (key, process) = match process {
            Ok(found) => found,
            Err(error) => return reader.answer(&self.panels.connections, Err(error)),
        };
        let Some(media_type) = given_type(process, &types).map(str::to_string) else {
            let picture = frame_picture(process, &types);
            return reader.answer(&self.panels.connections, picture);
        };
        process.reads_asked += 1;
        let request = process.reads_asked;
        let give = ToPanel::Give { request, media_type };
        process.waiting_reads.insert(request, WaitingRead { reader, types });
        self.panels.send_to(key, &give);
    }

    /// The panel of `key` gives what it shows for its read `request`; with
    /// nothing, the read gets its frame.
    pub(super) fn pane_gave(&mut self, key: PaneKey, request: u64, content: Option<Copied>) {
        let Some(process) = self.panels.get_mut(key) else { return };
        let Some(read) = process.waiting_reads.remove(&request) else { return };
        let copied = content.map_or_else(|| frame_picture(process, &read.types), Ok);
        read.reader.answer(&self.panels.connections, copied);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_only_for_a_picture() {
        let types = |list: &[&str]| list.iter().map(|wanted| wanted.to_string()).collect::<Vec<_>>();
        let buffer = std::env::temp_dir().join(format!("telier-test-{}-reading.buf", std::process::id()));
        let mut command = std::process::Command::new(env!("CARGO"));
        command.arg("--version").stdout(std::process::Stdio::null());
        let mut process = PanelProcess::spawn("board", "board".into(), command, None, buffer).expect("launched");
        assert!(frame_picture(&process, &[]).unwrap_err().contains("drawn nothing"));
        process.frame = Some((1, 1));
        process.frame_copy = vec![0xffffff];
        assert!(frame_picture(&process, &types(&["text/plain"])).unwrap_err().contains("gives none of text/plain"));
        for asked in [types(&[]), types(&["text/plain", PNG]), types(&["image/*"])] {
            assert!(
                matches!(frame_picture(&process, &asked), Ok(Copied::Bytes { media_type, .. }) if media_type == PNG)
            );
        }
        // Without a connection it gives nothing, whatever it said.
        process.gives = types(&[PNG]);
        assert_eq!(given_type(&process, &[]), None);
        process.connection = Some(1);
        assert_eq!(given_type(&process, &types(&["image/*"])), Some(PNG));
        assert_eq!(given_type(&process, &types(&["text/plain"])), None);
    }
}
