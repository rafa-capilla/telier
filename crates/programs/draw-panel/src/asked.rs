//! What other programs ask the drawing to do (`operations` of
//! `panels/draw.toml`), as the tools of its bar do: add strokes, as if
//! drawn with the mouse, undo and redo, and clear.

use crate::drawing::{Bounds, Item};
use pixel_canvas::Point;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// An operation asked, with its arguments read.
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// Add these strokes, in one change.
    Strokes(Vec<Item>),
    /// Undo so many changes, or as many as there are.
    Undo(u32),
    /// Redo so many changes, or as many as there are.
    Redo(u32),
    Clear,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Strokes {
    strokes: Vec<Vec<Point>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Times {
    #[serde(default = "once")]
    times: u32,
}

fn once() -> u32 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

fn arguments<T: DeserializeOwned>(input: &Value) -> Result<T, String> {
    T::deserialize(input).map_err(|error| error.to_string())
}

/// The operation `operation` with the arguments `input`. Strokes are each
/// their points, in pixels at scale 1 from the top left of the drawing: a
/// stroke without points, or a point that is not a number, is an error;
/// so are times that are not at least one.
pub fn read(operation: &str, input: &Value) -> Result<Asked, String> {
    let times = |input: &Value| match arguments::<Times>(input)?.times {
        0 => Err("times is less than one".to_string()),
        times => Ok(times),
    };
    match operation {
        "draw_strokes" => {
            let Strokes { strokes } = arguments(input)?;
            if strokes.iter().any(Vec::is_empty) {
                return Err("a stroke has no points".into());
            }
            if strokes.iter().flatten().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
                return Err("a point is not a number".into());
            }
            Ok(Asked::Strokes(strokes.into_iter().map(Item::Stroke).collect()))
        }
        "draw_undo" => Ok(Asked::Undo(times(input)?)),
        "draw_redo" => Ok(Asked::Redo(times(input)?)),
        "draw_clear" => arguments::<Nothing>(input).map(|_| Asked::Clear),
        other => Err(format!("the draw pane does not do {other}")),
    }
}

/// What every operation gives: where the user looks, `seen`, and the
/// whole drawing, `whole`, each as `{left, top, width, height}` in pixels
/// at scale 1 from the drawing's corner; and for undoing and redoing, how
/// many changes were, `done`.
pub fn result(seen: Bounds, whole: Bounds, done: Option<usize>) -> Map<String, Value> {
    let area = |(left, top, right, bottom): Bounds| json!({"left": left, "top": top, "width": right - left, "height": bottom - top});
    let mut result = Map::new();
    result.insert("seen".into(), area(seen));
    result.insert("whole".into(), area(whole));
    if let Some(done) = done {
        result.insert("done".into(), json!(done));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_are_lists_of_points() {
        let read_strokes = |input: Value| read("draw_strokes", &input);
        let strokes = read_strokes(json!({"strokes": [[[1, 2], [3.5, 4]], [[10, 10]]]}));
        let expected = vec![Item::Stroke(vec![(1.0, 2.0), (3.5, 4.0)]), Item::Stroke(vec![(10.0, 10.0)])];
        assert_eq!(strokes, Ok(Asked::Strokes(expected)));
        assert_eq!(read_strokes(json!({"strokes": []})), Ok(Asked::Strokes(vec![])));
        assert!(read_strokes(json!({"strokes": [[]]})).unwrap_err().contains("no points"));
        assert!(read_strokes(json!({"strokes": [[[1, 2, 3]]]})).is_err());
        assert!(read_strokes(json!({"strokes": [[["a", 2]]]})).is_err());
        assert!(read_strokes(json!({"lines": []})).is_err());
    }

    #[test]
    fn undoing_and_redoing_once_or_so_many_times_and_clearing() {
        assert_eq!(read("draw_undo", &json!({})), Ok(Asked::Undo(1)));
        assert_eq!(read("draw_redo", &json!({"times": 3})), Ok(Asked::Redo(3)));
        assert!(read("draw_undo", &json!({"times": 0})).unwrap_err().contains("less than one"));
        assert!(read("draw_undo", &json!({"times": -2})).is_err());
        assert_eq!(read("draw_clear", &json!({})), Ok(Asked::Clear));
        assert!(read("draw_clear", &json!({"all": true})).is_err());
        assert!(read("draw_more", &json!({})).unwrap_err().contains("does not do draw_more"));
    }

    #[test]
    fn the_result_says_what_is_seen_and_the_whole() {
        let result = result((10.0, 20.0, 110.0, 70.0), (0.0, 0.0, 500.0, 300.0), Some(2));
        assert_eq!(result["seen"], json!({"left": 10.0, "top": 20.0, "width": 100.0, "height": 50.0}));
        assert_eq!(result["whole"]["width"], json!(500.0));
        assert_eq!(result["done"], json!(2));
    }
}
