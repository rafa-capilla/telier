//! Box drawing (U+2500–U+257F) and block elements (U+2580–U+259F), drawn
//! to fit the cell exactly, so that lines join from one cell to the next
//! whatever the font has (or lacks).

use pixel_canvas::{blend, Canvas};

/// The arms of each box-drawing character, from U+2500: up, right, down and
/// left, each 0 (none), 1 (light), 2 (heavy) or 3 (double). Dashed lines
/// are drawn solid; arcs as corners; diagonals are left to the font.
const BOXES: [&str; 128] = [
    "0101", "0202", "1010", "2020", "0101", "0202", "1010", "2020", // ─━│┃┄┅┆┇
    "0101", "0202", "1010", "2020", "0110", "0210", "0120", "0220", // ┈┉┊┋┌┍┎┏
    "0011", "0012", "0021", "0022", "1100", "1200", "2100", "2200", // ┐┑┒┓└┕┖┗
    "1001", "1002", "2001", "2002", "1110", "1210", "2110", "1120", // ┘┙┚┛├┝┞┟
    "2120", "2210", "1220", "2220", "1011", "1012", "2011", "1021", // ┠┡┢┣┤┥┦┧
    "2021", "2012", "1022", "2022", "0111", "0112", "0211", "0212", // ┨┩┪┫┬┭┮┯
    "0121", "0122", "0221", "0222", "1101", "1102", "1201", "1202", // ┰┱┲┳┴┵┶┷
    "2101", "2102", "2201", "2202", "1111", "1112", "1211", "1212", // ┸┹┺┻┼┽┾┿
    "2111", "1121", "2121", "2112", "2211", "1122", "1221", "2212", // ╀╁╂╃╄╅╆╇
    "1222", "2122", "2221", "2222", "0101", "0202", "1010", "2020", // ╈╉╊╋╌╍╎╏
    "0303", "3030", "0310", "0130", "0330", "0013", "0031", "0033", // ═║╒╓╔╕╖╗
    "1300", "3100", "3300", "1003", "3001", "3003", "1310", "3130", // ╘╙╚╛╜╝╞╟
    "3330", "1013", "3031", "3033", "0313", "0131", "0333", "1303", // ╠╡╢╣╤╥╦╧
    "3101", "3303", "1313", "3131", "3333", "0110", "0011", "1001", // ╨╩╪╫╬╭╮╯
    "1100", "", "", "", "0001", "1000", "0100", "0010", // ╰╱╲╳╴╵╶╷
    "0002", "2000", "0200", "0020", "0201", "1020", "0102", "2010", // ╸╹╺╻╼╽╾╿
];

/// Whether `ch` is drawn here.
pub fn is_sprite(character: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&character)
}

/// Draws `ch` in the cell at `(x, y)` of `w`×`h` pixels, lines `t` thick.
/// Returns false if it is not one of the characters drawn here.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    canvas: &mut Canvas,
    character: char,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    thickness: i32,
    foreground: u32,
) -> bool {
    let code = character as u32;
    match code {
        0x2500..=0x257f => match BOXES[(code - 0x2500) as usize].as_bytes() {
            [up, right, down, left] => {
                arms(
                    canvas,
                    [*up - b'0', *right - b'0', *down - b'0', *left - b'0'],
                    x,
                    y,
                    width,
                    height,
                    thickness,
                    foreground,
                );
                true
            }
            _ => false,
        },
        0x2580..=0x259f => {
            block(canvas, code, x, y, width, height, foreground);
            true
        }
        _ => false,
    }
}

/// The four arms, from the middle of the cell to each side.
#[allow(clippy::too_many_arguments)]
fn arms(canvas: &mut Canvas, arms: [u8; 4], x: i32, y: i32, width: i32, height: i32, thickness: i32, foreground: u32) {
    let (center_x, center_y) = (x + width / 2, y + height / 2);
    let thick = |kind: u8| if kind == 2 { 2 * thickness } else { thickness };
    // How far an arm reaches into the middle: to cover the widest crossing
    // line, so that corners close.
    let widest = |first: u8, second: u8| match first.max(second) {
        0 => 0,
        3 => thickness + thickness / 2,
        other => thick(other) / 2 + thick(other) % 2,
    };
    let vertical_reach = widest(arms[1], arms[3]);
    let horizontal_reach = widest(arms[0], arms[2]);
    for (side, &kind) in arms.iter().enumerate() {
        if kind == 0 {
            continue;
        }
        let lines: Vec<(i32, i32)> = match kind {
            // Two thin lines either side of the middle.
            3 => vec![(-thickness - thickness / 2, thickness), (thickness, thickness)],
            other => vec![(-thick(other) / 2, thick(other))],
        };
        for (offset, line_thickness) in lines {
            match side {
                0 => rect(canvas, center_x + offset, y, line_thickness, center_y - y + vertical_reach, foreground),
                1 => rect(
                    canvas,
                    center_x - horizontal_reach,
                    center_y + offset,
                    x + width - center_x + horizontal_reach,
                    line_thickness,
                    foreground,
                ),
                2 => rect(
                    canvas,
                    center_x + offset,
                    center_y - vertical_reach,
                    line_thickness,
                    y + height - center_y + vertical_reach,
                    foreground,
                ),
                _ => rect(canvas, x, center_y + offset, center_x - x + horizontal_reach, line_thickness, foreground),
            }
        }
    }
}

/// Block elements: eighths, halves, quadrants and shades.
fn block(canvas: &mut Canvas, code: u32, x: i32, y: i32, width: i32, height: i32, foreground: u32) {
    let eighth_of_height = |eighths: i32| height * eighths / 8;
    let eighth_of_width = |eighths: i32| width * eighths / 8;
    let (half_width, half_height) = (width / 2, height / 2);
    let quads = |canvas: &mut Canvas, upper_left: bool, upper_right: bool, lower_left: bool, lower_right: bool| {
        for (on, quadrant_x, quadrant_y, quadrant_width, quadrant_height) in [
            (upper_left, x, y, half_width, half_height),
            (upper_right, x + half_width, y, width - half_width, half_height),
            (lower_left, x, y + half_height, half_width, height - half_height),
            (lower_right, x + half_width, y + half_height, width - half_width, height - half_height),
        ] {
            if on {
                rect(canvas, quadrant_x, quadrant_y, quadrant_width, quadrant_height, foreground);
            }
        }
    };
    match code {
        0x2580 => rect(canvas, x, y, width, half_height, foreground),
        0x2581..=0x2588 => {
            let eighths = (code - 0x2580) as i32;
            rect(canvas, x, y + height - eighth_of_height(eighths), width, eighth_of_height(eighths), foreground);
        }
        0x2589..=0x258f => {
            let eighths = (0x2590 - code) as i32;
            rect(canvas, x, y, eighth_of_width(eighths), height, foreground);
        }
        0x2590 => rect(canvas, x + half_width, y, width - half_width, height, foreground),
        0x2591..=0x2593 => {
            // Shades: the colour over what is there, a quarter to three
            // quarters.
            let alpha = (code - 0x2590) * 64;
            for row in y.max(0)..(y + height).min(canvas.height as i32) {
                for column in x.max(0)..(x + width).min(canvas.width as i32) {
                    let at = (row * canvas.width as i32 + column) as usize;
                    canvas.pixels[at] = blend(canvas.pixels[at], foreground, alpha);
                }
            }
        }
        0x2594 => rect(canvas, x, y, width, eighth_of_height(1), foreground),
        0x2595 => rect(canvas, x + width - eighth_of_width(1), y, eighth_of_width(1), height, foreground),
        0x2596 => quads(canvas, false, false, true, false),
        0x2597 => quads(canvas, false, false, false, true),
        0x2598 => quads(canvas, true, false, false, false),
        0x2599 => quads(canvas, true, false, true, true),
        0x259a => quads(canvas, true, false, false, true),
        0x259b => quads(canvas, true, true, true, false),
        0x259c => quads(canvas, true, true, false, true),
        0x259d => quads(canvas, false, true, false, false),
        0x259e => quads(canvas, false, true, true, false),
        _ => quads(canvas, false, true, true, true),
    }
}

fn rect(canvas: &mut Canvas, x: i32, y: i32, width: i32, height: i32, color: u32) {
    if width > 0 && height > 0 {
        canvas.rect(x, y, width, height, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(character: char) -> Vec<u32> {
        let mut pixels = vec![0u32; 8 * 8];
        let mut canvas = Canvas { pixels: &mut pixels, width: 8, height: 8 };
        assert!(draw(&mut canvas, character, 0, 0, 8, 8, 1, 1));
        pixels
    }

    #[test]
    fn lines_reach_the_sides() {
        let horizontal = cell('─');
        assert!((0..8).all(|x| horizontal[4 * 8 + x] == 1), "across the whole cell");
        assert_eq!(horizontal[0], 0);
        let corner = cell('┌');
        assert_eq!(corner[4 * 8 + 7], 1, "to the right");
        assert_eq!(corner[7 * 8 + 4], 1, "down");
        assert_eq!(corner[4 * 8], 0, "not to the left");
        assert_eq!(corner[4], 0, "not up");
    }

    #[test]
    fn blocks() {
        let lower = cell('▄');
        assert_eq!((lower[3 * 8], lower[4 * 8]), (0, 1));
        let full = cell('█');
        assert!(full.iter().all(|&pixel| pixel == 1));
        let mut pixels = vec![0u32; 4];
        assert!(!draw(&mut Canvas { pixels: &mut pixels, width: 2, height: 2 }, 'a', 0, 0, 2, 2, 1, 1));
    }

    #[test]
    fn the_table_is_whole() {
        assert_eq!(BOXES.iter().filter(|spec| spec.is_empty()).count(), 3, "only the diagonals");
        assert!(BOXES.iter().all(|spec| spec.is_empty() || spec.bytes().all(|byte| (b'0'..=b'3').contains(&byte))));
    }
}
