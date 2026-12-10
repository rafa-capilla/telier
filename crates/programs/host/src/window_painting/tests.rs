use super::*;
use color_theme::DARK;

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect { x, y, width, height }
}

const NO_BAR: PaneBarStyle = PaneBarStyle { height: 0, font: None };

#[test]
fn frames_the_background_between_them() {
    let (width, height) = (10u32, 4u32);
    let left = vec![7u32; 4 * 4];
    let panes = [
        PaneView {
            rect: rect(0, 0, 4, 4),
            title: "a",
            tag: None,
            frame: Some((4, 4)),
            pixels: &left,
            has_bar: true,
            has_menu: true,
            pin: None,
            controls: Vec::new(),
        },
        PaneView {
            rect: rect(6, 0, 4, 4),
            title: "b",
            tag: None,
            frame: None,
            pixels: &[],
            has_bar: true,
            has_menu: true,
            pin: None,
            controls: Vec::new(),
        },
    ];
    let mut pixels = vec![0; (width * height) as usize];
    paint_window(&mut pixels, (width, height), &panes, Some(1), 1, &NO_BAR, &Overlays::default());
    let row = |index: usize| &pixels[index * 10..index * 10 + 10];
    // Inner row: left frame, the window between them, the focused pane
    // with no border; without a bar, nothing marks it.
    let inner = [7, 7, 7, 7, DARK.window, DARK.window, DARK.pane_background, DARK.pane_background];
    assert_eq!(row(1)[..8], inner);
    assert_eq!(row(0)[6..], [DARK.pane_background; 4]);
}

#[test]
fn a_frame_smaller_than_its_pane_is_padded() {
    let frame = vec![1u32; 2];
    let panes = [PaneView {
        rect: rect(0, 0, 4, 2),
        title: "a",
        tag: None,
        frame: Some((2, 1)),
        pixels: &frame,
        has_bar: true,
        has_menu: true,
        pin: None,
        controls: Vec::new(),
    }];
    let mut pixels = vec![0; 8];
    paint_window(&mut pixels, (4, 2), &panes, None, 0, &NO_BAR, &Overlays::default());
    let background = DARK.pane_background;
    assert_eq!(pixels, vec![1, 1, background, background, background, background, background, background]);
}

#[test]
fn frames_start_under_the_bar_of_each_pane() {
    let frame = vec![1u32; 2];
    let panes = [
        PaneView {
            rect: rect(0, 0, 2, 2),
            title: "a",
            tag: None,
            frame: Some((2, 1)),
            pixels: &frame,
            has_bar: true,
            has_menu: true,
            pin: None,
            controls: Vec::new(),
        },
        PaneView {
            rect: rect(0, 2, 2, 2),
            title: "b",
            tag: None,
            frame: Some((2, 1)),
            pixels: &frame,
            has_bar: true,
            has_menu: true,
            pin: None,
            controls: Vec::new(),
        },
    ];
    let mut pixels = vec![0; 8];
    let bar = PaneBarStyle { height: 1, font: None };
    paint_window(&mut pixels, (2, 4), &panes, None, 0, &bar, &Overlays::default());
    assert_eq!(pixels, vec![DARK.bar, DARK.bar, 1, 1, DARK.bar, DARK.bar, 1, 1]);
}

#[test]
fn dragging_veils_the_panes() {
    let white = vec![0xffffff; 20 * 20];
    let panes = [PaneView {
        rect: rect(0, 0, 20, 20),
        title: "a",
        tag: None,
        frame: Some((20, 20)),
        pixels: &white,
        has_bar: false,
        has_menu: true,
        pin: None,
        controls: Vec::new(),
    }];
    let mut pixels = vec![0; 20 * 20];
    let overlays = Overlays { drag_veil: Some(rect(0, 0, 20, 20)), ..Default::default() };
    paint_window(&mut pixels, (20, 20), &panes, None, 1, &NO_BAR, &overlays);
    // Far from white: the veil hides what was there.
    let inside = pixels[10 * 20 + 10];
    assert!((inside >> 16 & 0xff) < 0x80 && (inside >> 8 & 0xff) < 0x80, "{inside:06x}");
}

#[test]
fn the_drop_preview_is_tinted() {
    let mut pixels = vec![0; 4];
    let overlays = Overlays { drop_preview: Some(rect(0, 0, 1, 1)), ..Default::default() };
    paint_window(&mut pixels, (2, 2), &[], None, 0, &NO_BAR, &overlays);
    assert_ne!(pixels[0], DARK.window);
    assert_eq!(pixels[1], DARK.window);
}

#[test]
fn the_side_bar_marks_the_workspace_in_front_and_under_the_pointer() {
    let (width, height) = (40, 30);
    let mut pixels = vec![0; (width * height) as usize];
    let rows = [
        SideRow {
            label: "p",
            rect: rect(0, 0, 20, 10),
            is_project: true,
            is_front: true,
            is_hovered: false,
            is_close_hovered: false,
        },
        SideRow {
            label: "a",
            rect: rect(0, 10, 20, 10),
            is_project: false,
            is_front: true,
            is_hovered: false,
            is_close_hovered: false,
        },
        SideRow {
            label: "b",
            rect: rect(0, 20, 20, 10),
            is_project: false,
            is_front: false,
            is_hovered: true,
            is_close_hovered: false,
        },
    ];
    let folder =
        SideFolder { group: 0, tab: rect(0, 0, 20, 9), body: rect(0, 10, 20, 20), add_workspace: Rect::default() };
    let side_bar = SideBar {
        rect: rect(0, 0, 20, 30),
        rows: &rows,
        folders: &[(folder, true)],
        add_project: Rect::default(),
        hovered_plus: None,
        outer_side: Edge::Left,
    };
    let overlays = Overlays { side_bar: Some(side_bar), palette: DARK, ..Default::default() };
    paint_window(&mut pixels, (width, height), &[], None, 2, &PaneBarStyle { height: 10, font: None }, &overlays);
    let at = |x: u32, y: u32| pixels[(y * width + x) as usize];
    // The workspace in front lit from its left, the one under the pointer
    // a step toward the text; the gap under the folder's tab empty.
    let lit = pixel_canvas::blend(DARK.bar, DARK.active, pixel_canvas::ACTIVE_LIGHT.0);
    let hovered = highlight(DARK.bar, DARK.bar_foreground);
    assert_eq!((at(0, 15), at(10, 25), at(10, 9)), (lit, hovered, DARK.window));
    assert_ne!(at(10, 15), DARK.bar);
    assert_eq!((at(21, 5), at(30, 5)), (DARK.window, DARK.window));
}

#[test]
fn the_new_pane_under_the_pointer_is_marked() {
    let mut pixels = vec![0; 180 * 58];
    let icon = crate::panel_icon::read(crate::panel_icon::OTHER).unwrap();
    let button = |label, x| KindButton { label, icon: &icon, rect: rect(x, 0, 58, 58) };
    let buttons = [button("terminal", 0), button("text", 58)];
    let kinds_bar = KindsBar { rect: rect(0, 0, 180, 58), buttons: &buttons, hovered: Some(1) };
    let overlays = Overlays { kinds_bar: Some(kinds_bar), ..Default::default() };
    paint_window(&mut pixels, (180, 58), &[], None, 0, &NO_BAR, &overlays);
    let at = |x: usize, y: usize| pixels[y * 180 + x];
    // The `+` and the drawing light up, on a lighter background.
    assert_eq!((at(19, 12), at(58 + 19, 12)), (DARK.bar_dim, DARK.accent));
    let lit = highlight(DARK.window, DARK.bar_foreground);
    assert_eq!((at(2, 2), at(58 + 2, 2), at(150, 2)), (DARK.window, lit, DARK.window));
    let painted = |left: usize, color| (0..26).any(|step| at(left + 31, 8 + step) == color);
    assert!(painted(0, DARK.bar_dim) && painted(58, DARK.accent) && !painted(58, DARK.bar_dim));
    // The room around the `+` breaks the drawing.
    assert_eq!(at(25, 18), DARK.window);
}

#[test]
fn hovering_close_paints_it_red() {
    let mut pixels = vec![0; 60 * 10];
    let rects = crate::window_layout::window_buttons(rect(0, 0, 60, 10), 10);
    let buttons = Some(WindowButtons { rects, maximized: false, hovered: Some(2) });
    let overlays = Overlays { window_buttons: buttons, ..Default::default() };
    paint_window(&mut pixels, (60, 10), &[], None, 0, &NO_BAR, &overlays);
    assert_eq!(pixels[rects[2].x as usize], DARK.error);
    assert_eq!(pixels[rects[0].x as usize], DARK.window);
}

#[test]
fn labels() {
    assert_eq!(pane_title("terminal", "~/projects"), "~/projects");
    assert_eq!(pane_title("pins", ""), "pins");
    assert_eq!(separate_window_title("results", "text", "notes.md"), "notes.md · results");
    assert_eq!(separate_window_title("pin-2", "pins", ""), "pins · pin-2");
}

#[test]
fn round_corners_show_what_is_under_them() {
    let white = vec![0xffffff; 20 * 20];
    let pane = PaneView {
        rect: rect(0, 0, 20, 20),
        title: "a",
        tag: None,
        frame: Some((20, 20)),
        pixels: &white,
        has_bar: false,
        has_menu: true,
        pin: None,
        controls: Vec::new(),
    };
    let paint = |corner_radius| {
        let mut pixels = vec![0; 20 * 20];
        let overlays = Overlays { corner_radius, ..Default::default() };
        paint_window(&mut pixels, (20, 20), std::slice::from_ref(&pane), None, 1, &NO_BAR, &overlays);
        pixels
    };
    let rounded = paint(6);
    for corner in [0, 19, 19 * 20, 20 * 20 - 1] {
        assert_eq!(rounded[corner], DARK.window, "{corner}");
    }
    assert_eq!(rounded[10 * 20 + 10], 0xffffff);
    assert_eq!(paint(0)[0], 0xffffff);
}

#[test]
fn the_drawings_of_the_corner_are_read() {
    for drawing in [&*super::bars::SYSTEM, &*super::bars::SUN, &*super::bars::MOON, &*super::bars::GEAR] {
        assert!(!drawing.is_empty());
    }
}
