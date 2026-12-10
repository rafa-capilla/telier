//! The colours on a light background, where bright ones are hard to see.

/// telier's light background.
const BACKGROUND: [u8; 3] = [0xfa, 0xf4, 0xe6];
/// The contrast that a colour has at least.
const CONTRAST: f32 = 2.2;

/// The colour, darker if it needs to be. Those that are almost grey or white
/// stay: they are details over another colour.
pub fn on_light(color: [u8; 3]) -> [u8; 3] {
    let (least, most) = (color.iter().min().copied().unwrap_or(0), color.iter().max().copied().unwrap_or(0));
    let is_detail = u32::from(most - least) < 90 || least > 140;
    let mut part = 1.0;
    let mut darker = color;
    while !is_detail && contrast(darker) < CONTRAST && part > 0.3 {
        part -= 0.02;
        darker = color.map(|channel| (f32::from(channel) * part).round() as u8);
    }
    darker
}

fn contrast(color: [u8; 3]) -> f32 {
    (luminance(BACKGROUND) + 0.05) / (luminance(color) + 0.05)
}

fn luminance(color: [u8; 3]) -> f32 {
    let [red, green, blue] = color.map(|channel| (f32::from(channel) / 255.0).powf(2.2));
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}
