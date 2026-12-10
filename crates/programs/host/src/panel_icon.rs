//! The drawings of the kinds of panel: lines read from the little of SVG
//! they use (`path` with absolute M, L, H, V, C and Z, `rect` and `circle`,
//! in a square of side [`SIDE`]), to be stroked in whatever colour.

use pixel_canvas::Point;

/// The side of the square the drawings are made in.
pub const SIDE: f32 = 24.0;
/// The width of their lines.
pub const STROKE: f32 = 1.6;
/// The drawing of a kind that has none.
pub const OTHER: &str = include_str!("../../../../assets/panels/other.svg");

/// The lines of a drawing, each a run of points.
pub type PanelIcon = Vec<Vec<Point>>;

/// How far the handles of a curve go for a quarter of a circle of radius 1.
const QUARTER: f32 = 0.552_285;
const CURVE_STEPS: usize = 10;

/// The lines of `svg`; `None` when it has something else than what is read.
pub fn read(svg: &str) -> Option<PanelIcon> {
    let mut lines = Vec::new();
    for tag in svg.split('<').skip(1) {
        let tag = tag.split('>').next()?.trim_end_matches('/');
        let number = |name: &str| attribute(tag, name)?.parse::<f32>().ok();
        match tag.split_whitespace().next()? {
            "svg" | "/svg" => {}
            "path" => lines.extend(path(attribute(tag, "d")?)?),
            "rect" => {
                let corner = (number("x")?, number("y")?);
                lines.push(rounded(corner, (number("width")?, number("height")?), number("rx").unwrap_or(0.0)));
            }
            "circle" => {
                let (x, y, radius) = (number("cx")?, number("cy")?, number("r")?);
                lines.push(rounded((x - radius, y - radius), (2.0 * radius, 2.0 * radius), radius));
            }
            _ => return None,
        }
    }
    Some(lines)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..].split('"').next()
}

fn path(data: &str) -> Option<PanelIcon> {
    let mut lines: PanelIcon = Vec::new();
    let commands = data.char_indices().filter(|(_, letter)| letter.is_ascii_alphabetic()).map(|(index, _)| index);
    let starts: Vec<usize> = commands.chain([data.len()]).collect();
    for piece in starts.windows(2) {
        let (command, numbers) = data[piece[0]..piece[1]].split_at(1);
        let numbers: Vec<f32> = numbers
            .split([' ', ','])
            .filter(|number| !number.is_empty())
            .map(|number| number.parse().ok())
            .collect::<Option<_>>()?;
        if let ("M", [x, y]) = (command, &numbers[..]) {
            lines.push(vec![(*x, *y)]);
            continue;
        }
        let line = lines.last_mut()?;
        let from = *line.last()?;
        match (command, &numbers[..]) {
            ("L", [x, y]) => line.push((*x, *y)),
            ("H", [x]) => line.push((*x, from.1)),
            ("V", [y]) => line.push((from.0, *y)),
            ("C", [start_x, start_y, end_x, end_y, x, y]) => {
                curve(line, (*start_x, *start_y), (*end_x, *end_y), (*x, *y));
            }
            ("Z", []) => line.push(line[0]),
            _ => return None,
        }
    }
    Some(lines)
}

/// Adds to `line` the curve from its end to `to`.
fn curve(line: &mut Vec<Point>, near_start: Point, near_end: Point, to: Point) {
    let from = line[line.len() - 1];
    for step in 1..=CURVE_STEPS {
        let part = step as f32 / CURVE_STEPS as f32;
        let rest = 1.0 - part;
        let along = |start: f32, first: f32, second: f32, end: f32| {
            rest.powi(3) * start
                + 3.0 * rest * rest * part * first
                + 3.0 * rest * part * part * second
                + part.powi(3) * end
        };
        line.push((along(from.0, near_start.0, near_end.0, to.0), along(from.1, near_start.1, near_end.1, to.1)));
    }
}

/// A rectangle with round corners, closed.
fn rounded((left, top): Point, (width, height): Point, radius: f32) -> Vec<Point> {
    let (right, bottom, handle) = (left + width, top + height, radius * (1.0 - QUARTER));
    let mut line = vec![(left + radius, top), (right - radius, top)];
    curve(&mut line, (right - handle, top), (right, top + handle), (right, top + radius));
    line.push((right, bottom - radius));
    curve(&mut line, (right, bottom - handle), (right - handle, bottom), (right - radius, bottom));
    line.push((left + radius, bottom));
    curve(&mut line, (left + handle, bottom), (left, bottom - handle), (left, bottom - radius));
    line.push((left, top + radius));
    curve(&mut line, (left, top + handle), (left + handle, top), (left + radius, top));
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        let lines = read("<svg><path d=\"M1 2H5V6L1 6ZM0 0L1.5,2\"/></svg>").unwrap();
        assert_eq!(lines[0], [(1.0, 2.0), (5.0, 2.0), (5.0, 6.0), (1.0, 6.0), (1.0, 2.0)]);
        assert_eq!(lines[1], [(0.0, 0.0), (1.5, 2.0)]);
        let curved = read("<path d=\"M0 0C0 5 5 10 10 10\"/>").unwrap();
        assert_eq!((curved[0].len(), curved[0].last()), (CURVE_STEPS + 1, Some(&(10.0, 10.0))));
    }

    #[test]
    fn a_circle_keeps_its_radius() {
        let lines = read("<circle cx=\"12\" cy=\"12\" r=\"9\"/>").unwrap();
        assert!(lines[0].iter().all(|(x, y)| ((x - 12.0).hypot(y - 12.0) - 9.0).abs() < 0.02));
        assert_eq!(lines[0].first(), lines[0].last());
    }

    #[test]
    fn what_is_not_read() {
        for wrong in
            ["<path d=\"M1 2a1 1 0 0 1 2 2\"/>", "<path d=\"L1 2\"/>", "<path d=\"M1\"/>", "<text/>", "<rect/>"]
        {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
