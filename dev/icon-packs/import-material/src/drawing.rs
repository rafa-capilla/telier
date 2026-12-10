//! From SVG to outlines filled with one colour each.

use crate::light::on_light;
use std::collections::BTreeMap;
use usvg::tiny_skia_path::{PathSegment, PathStroker, Transform};
use usvg::{FillRule, Group, Node, Paint, PaintOrder, Path, Tree};

/// What a whole side is in the file.
const SIDE: f32 = 16384.0;

pub fn encode(svg: &[u8]) -> Result<Vec<u8>, String> {
    let tree = Tree::from_data(svg, &usvg::Options::default()).map_err(|error| error.to_string())?;
    // In the middle of a square.
    let (width, height) = (tree.size().width(), tree.size().height());
    let side = width.max(height);
    let square =
        Transform::from_translate((side - width) / 2.0, (side - height) / 2.0).post_scale(SIDE / side, SIDE / side);
    let mut layers = Vec::new();
    group(tree.root(), 1.0, square, &mut layers)?;
    let mut bytes = vec![u8::try_from(layers.len()).map_err(|error| error.to_string())?];
    bytes.extend(layers.into_iter().flatten());
    Ok(bytes)
}

/// Clips are not followed: four drawings have one, and it only shows in
/// `folder-cloud-functions`.
fn group(group_node: &Group, opacity: f32, square: Transform, layers: &mut Vec<Vec<u8>>) -> Result<(), String> {
    let opacity = opacity * group_node.opacity().get();
    for node in group_node.children() {
        match node {
            Node::Group(inner) => group(inner, opacity, square, layers)?,
            Node::Path(path) => shape(path, opacity, square, layers)?,
            Node::Image(_) | Node::Text(_) => return Err("an image or text".into()),
        }
    }
    Ok(())
}

fn shape(path: &Path, opacity: f32, square: Transform, layers: &mut Vec<Vec<u8>>) -> Result<(), String> {
    if !path.is_visible() {
        return Ok(());
    }
    let transform = path.abs_transform().post_concat(square);
    let mut made = Vec::new();
    if let Some(fill) = path.fill() {
        let color = color(fill.paint(), opacity * fill.opacity().get());
        made.push(layer(path.data(), transform, color, fill.rule() == FillRule::EvenOdd)?);
    }
    if let Some(stroke) = path.stroke() {
        let color = color(stroke.paint(), opacity * stroke.opacity().get());
        let pen = stroke.to_tiny_skia();
        if let Some(outline) = PathStroker::new().stroke(path.data(), &pen, 64.0) {
            made.push(layer(&outline, transform, color, false)?);
        }
    }
    if path.paint_order() == PaintOrder::StrokeAndFill {
        made.reverse();
    }
    layers.extend(made);
    Ok(())
}

/// Red, green, blue and alpha. A gradient is the mean of its colours.
fn color(paint: &Paint, opacity: f32) -> [u8; 4] {
    let stops = match paint {
        Paint::Color(color) => return [color.red, color.green, color.blue, alpha(opacity)],
        Paint::LinearGradient(gradient) => gradient.stops(),
        Paint::RadialGradient(gradient) => gradient.stops(),
        Paint::Pattern(_) => return [128, 128, 128, alpha(opacity)],
    };
    let count = stops.len() as f32;
    let mean = |value: &dyn Fn(&usvg::Stop) -> f32| stops.iter().map(value).sum::<f32>() / count;
    let channels: [f32; 4] = [
        mean(&|stop| f32::from(stop.color().red)),
        mean(&|stop| f32::from(stop.color().green)),
        mean(&|stop| f32::from(stop.color().blue)),
        mean(&|stop| stop.opacity().get()),
    ];
    [channels[0] as u8, channels[1] as u8, channels[2] as u8, alpha(opacity * channels[3])]
}

fn alpha(opacity: f32) -> u8 {
    (opacity * 255.0).round() as u8
}

fn layer(
    path: &usvg::tiny_skia_path::Path,
    transform: Transform,
    color: [u8; 4],
    even_odd: bool,
) -> Result<Vec<u8>, String> {
    let path = path.clone().transform(transform).ok_or("a path that cannot be placed")?;
    let light = on_light([color[0], color[1], color[2]]);
    let mut bytes = color.to_vec();
    bytes.extend([light[0], light[1], light[2], u8::from(even_odd)]);
    let count = u16::try_from(path.segments().count()).map_err(|error| error.to_string())?;
    bytes.extend(count.to_le_bytes());
    for segment in path.segments() {
        let (kind, points) = match segment {
            PathSegment::MoveTo(to) => (0, vec![to]),
            PathSegment::LineTo(to) => (1, vec![to]),
            PathSegment::QuadTo(handle, to) => (2, vec![handle, to]),
            PathSegment::CubicTo(first, second, to) => (3, vec![first, second, to]),
            PathSegment::Close => (4, vec![]),
        };
        bytes.push(kind);
        for point in points {
            for value in [point.x, point.y] {
                bytes.extend((value.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
            }
        }
    }
    Ok(bytes)
}

pub fn pack(drawings: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut bytes = b"MVI1".to_vec();
    bytes.extend((drawings.len() as u32).to_le_bytes());
    for (name, drawing) in drawings {
        bytes.push(u8::try_from(name.len()).map_err(|error| error.to_string())?);
        bytes.extend(name.as_bytes());
        bytes.extend((drawing.len() as u32).to_le_bytes());
        bytes.extend(drawing);
    }
    Ok(bytes)
}
