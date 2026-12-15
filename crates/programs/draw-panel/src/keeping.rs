//! What the draw pane keeps with its pane (`pane.state`), so that it comes
//! back as it was: its strokes and images, and whether it smooths. What
//! does not fit in the state goes to a file of its own in telier's state
//! folder, named after the draw pane.

use crate::drawing::{Drawing, Item};
use crate::image::Image;
use crate::view::View;
use base64::prelude::{Engine, BASE64_STANDARD};
use panel_protocol::MAX_STATE;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Room left in the state for what is not the items.
const ROOM_FOR_THE_REST: usize = 1024;

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// The name of its file, the same as long as the pane lives.
    id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    smooths: bool,
    /// How near and from where it was seen.
    #[serde(default, skip_serializing_if = "is_default")]
    view: View,
    /// The items, if they fit in the state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    items: Vec<KeptItem>,
    /// Whether they went to the file, because they do not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    in_file: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum KeptItem {
    /// Its points, a tenth of a pixel at scale 1 being as close as it
    /// keeps them.
    Stroke(Vec<[f32; 2]>),
    Image {
        corner: [f32; 2],
        size: [f32; 2],
        png: String,
    },
}

fn is_default(view: &View) -> bool {
    *view == View::default()
}

fn kept_items(drawing: &Drawing) -> Vec<KeptItem> {
    let tenth = |value: f32| (value * 10.0).round() / 10.0;
    drawing
        .items()
        .map(|item| match item {
            Item::Stroke(points) => KeptItem::Stroke(points.iter().map(|&(x, y)| [tenth(x), tenth(y)]).collect()),
            Item::Image(image) => KeptItem::Image {
                corner: [image.corner.0, image.corner.1],
                size: [image.size.0, image.size.1],
                png: BASE64_STANDARD.encode(image.png.as_slice()),
            },
        })
        .collect()
}

fn items_of(kept: Vec<KeptItem>) -> Vec<Item> {
    kept.into_iter()
        .filter_map(|item| match item {
            KeptItem::Stroke(points) => Some(Item::Stroke(points.into_iter().map(|[x, y]| (x, y)).collect())),
            KeptItem::Image { corner, size, png } => {
                let bytes = BASE64_STANDARD.decode(png).ok()?;
                let mut image = Image::from_png(&bytes, (corner[0], corner[1]), 1.0).ok()?;
                image.size = (size[0], size[1]);
                Some(Item::Image(image))
            }
        })
        .collect()
}

/// Where the items of the draw pane `id` go when they do not fit in the
/// state.
fn file_of(id: &str) -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("draw").join(format!("{id}.json")))
}

/// What to keep of `drawing`, which is the draw pane `id`, seen with
/// `view`; none if there is nothing.
pub fn state(drawing: &Drawing, id: &str, view: View) -> Option<String> {
    let items = kept_items(drawing);
    let file = file_of(id);
    if items.is_empty() && !drawing.smooths && is_default(&view) {
        file.map(std::fs::remove_file);
        return None;
    }
    let mut kept = Kept { id: id.to_string(), smooths: drawing.smooths, view, items, in_file: false };
    let whole = serde_json::to_string(&kept).ok()?;
    if whole.len() <= MAX_STATE - ROOM_FOR_THE_REST {
        file.map(std::fs::remove_file);
        return Some(whole);
    }
    let file = file?;
    let written = serde_json::to_string(&kept.items).map_err(|error| error.to_string()).and_then(|text| {
        let folder = file.parent().expect("a file in a folder");
        std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, text)).map_err(|error| error.to_string())
    });
    if let Err(error) = written {
        eprintln!("telier-draw: cannot keep the drawing in {}: {error}", file.display());
        return None;
    }
    kept.items.clear();
    kept.in_file = true;
    serde_json::to_string(&kept).ok()
}

/// The drawing kept in `state`, the name of its draw pane and its view.
pub fn restored(state: &str) -> Option<(Drawing, String, View)> {
    let mut kept: Kept = serde_json::from_str(state).ok()?;
    if kept.in_file {
        let file = file_of(&kept.id)?;
        let read = std::fs::read_to_string(&file).map_err(|error| error.to_string());
        match read.and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string())) {
            Ok(items) => kept.items = items,
            Err(error) => eprintln!("telier-draw: cannot read the drawing in {}: {error}", file.display()),
        }
    }
    Some((Drawing::with_items(items_of(kept.items), kept.smooths), kept.id, kept.view))
}

/// A name for a new draw pane, its own among the others.
pub fn new_id() -> String {
    let nanoseconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("{:x}-{nanoseconds:x}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_and_images_come_back_as_they_were_kept() {
        let mut drawing = Drawing::default();
        drawing.press((1.04, 2.0));
        drawing.drag((5.5, 6.25));
        drawing.release();
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&[255, 0, 0]).unwrap();
        drawing.add(vec![Item::Image(Image::from_png(&png, (10.0, 10.0), 2.0).unwrap())]);
        drawing.smooths = true;
        let view = View { zoom: 2.0, corner: (-10.0, 30.0) };
        let state = state(&drawing, "test", view).unwrap();
        let (back, id, seen) = restored(&state).unwrap();
        assert_eq!((id.as_str(), seen), ("test", view));
        assert!(back.smooths);
        let items: Vec<&Item> = back.items().collect();
        assert_eq!(items[0], &Item::Stroke(vec![(1.0, 2.0), (5.5, 6.3)]));
        assert!(matches!(items[1], Item::Image(image) if image.size == (0.5, 0.5) && *image.png == png));
    }

    #[test]
    fn an_empty_drawing_keeps_nothing() {
        assert_eq!(state(&Drawing::default(), "test", View::default()), None);
        assert_eq!(restored("not a state").map(|(_, id, _)| id), None);
    }
}
