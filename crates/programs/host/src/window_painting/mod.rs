//! Painting the window: for each pane, the host's bar with its name, title,
//! menu and close buttons, and under it the pane's last frame, with the
//! window's background between panes; a frame around the focused pane, where a dragged pane would go, the bars
//! of tabs, the section of new panes, the list of new panes of an empty
//! workspace, the menus and the window's buttons. It paints into a plain
//! slice of pixels, so that it can be tested without a window.

use crate::panel_icon::PanelIcon;
use crate::placement::floating;
use crate::window_chrome::{CornerButton, CornerCell};
use crate::window_layout::{self, bar_button, BarButton, SideFolder};
use crate::window_state::ThemeChoice;
mod alert;
mod bars;
mod notice;
mod pixels;
mod signs;

use alert::paint_alert;
pub use alert::AlertView;
use bars::{
    paint_cell_grid, paint_corner_cell, paint_kind_picker, paint_kinds_bar, paint_menu, paint_menu_button,
    paint_panel_icon, paint_side_bar, paint_tab_bar, paint_window_buttons,
};
use color_theme::{highlight, Palette};
use notice::paint_notice;
use pixel_canvas::Corners;
use pixel_canvas::Typeface;
use pixel_canvas::{centred_baseline, fit_text, light_at, Canvas, ACTIVE_LIGHT};
use pixels::{centred_text, Pixels};
use signs::{paint_arrow_in, paint_pushpin, paint_swap_sign, paint_trash_sign};
use workbench::geometry::{Edge, Rect};

/// The bar above each pane: its height and the font of its text.
pub struct PaneBarStyle<'a> {
    pub height: u32,
    /// The font and its size; `None` paints the bars without text.
    pub font: Option<(&'a dyn Typeface, f32)>,
}

/// What the bar of a pane says at its left: what it shows, or its kind.
pub fn pane_title<'a>(kind: &'a str, title: &'a str) -> &'a str {
    if title.is_empty() {
        kind
    } else {
        title
    }
}

/// What the desktop calls the window of a pane: what it shows and its name.
pub fn separate_window_title(name: &str, kind: &str, title: &str) -> String {
    format!("{} · {name}", pane_title(kind, title))
}

/// What the bar of a pane says at its right: its name, which is how it is
/// reached, after the drawing of its kind.
#[derive(Clone, Copy)]
pub struct PaneTag<'a> {
    pub name: &'a str,
    pub icon: Option<&'a PanelIcon>,
}

/// What is shown of a pane: its place, its bar and its last frame.
pub struct PaneView<'a> {
    pub rect: Rect,
    pub title: &'a str,
    /// A dialog has none.
    pub tag: Option<PaneTag<'a>>,
    /// Size of the frame in `pixels`, if it has drawn one.
    pub frame: Option<(u32, u32)>,
    pub pixels: &'a [u32],
    /// Whether it has a bar: the workshop has none.
    pub has_bar: bool,
    /// Whether its bar has the menu (≡): a dialog's has not.
    pub has_menu: bool,
    /// Whether it is pinned, if it can be (a pane of the tiling): a
    /// pushpin on its bar, lit when it is.
    pub pin: Option<bool>,
    /// The controls of its bar, from close leftwards: each drawing, and
    /// whether it is on.
    pub controls: Vec<(&'a PanelIcon, bool)>,
}

/// A bar of tabs (projects or workspaces): a tab for each, with its close
/// button, and a `+`.
pub struct TabBar<'a> {
    pub rect: Rect,
    pub tabs: &'a [(&'a str, Rect)],
    pub front: Option<usize>,
    /// The one under the pointer, and whether on its close button.
    pub hovered: Option<usize>,
    pub close_hovered: bool,
    /// Whether its `+` is under the pointer.
    pub plus_hovered: bool,
    pub plus: Rect,
    /// Where the tabs go: the line along them fades up to its end.
    pub room: Rect,
    /// The side of the bar the panes are on: the tabs face them, with the
    /// line along them there, and their round corners on the other side.
    pub panes_side: Edge,
    pub background: u32,
    pub front_background: u32,
}

/// The side bar of tabs: a row for each project, with its workspaces
/// indented under it, and a row with `+`. The strip at its side that
/// resizes it is a gap, like those between the panes.
pub struct SideBar<'a> {
    pub rect: Rect,
    /// The tabs of the projects and the rows of their workspaces.
    pub rows: &'a [SideRow<'a>],
    /// Each project as a folder, and whether it is the one in front.
    pub folders: &'a [(SideFolder, bool)],
    pub add_project: Rect,
    /// The row to add a workspace or a project under the pointer.
    pub hovered_plus: Option<Rect>,
    /// The window's edge it is on: the workspace in front is lit from it.
    pub outer_side: Edge,
}

/// A row of the side bar.
pub struct SideRow<'a> {
    pub label: &'a str,
    pub rect: Rect,
    /// A project's tab: not indented.
    pub is_project: bool,
    /// The project in front, or its workspace in front.
    pub is_front: bool,
    /// Under the pointer, and its close button.
    pub is_hovered: bool,
    pub is_close_hovered: bool,
}

/// The section of new panes: a tile for each kind, with the one under
/// the pointer lit.
pub struct KindsBar<'a> {
    pub rect: Rect,
    pub buttons: &'a [KindButton<'a>],
    pub hovered: Option<usize>,
}

/// The picker of a new pane, from the keyboard: its box, what is typed
/// (or, before anything is, that typing filters) and the tiles that match,
/// with the chosen one lit.
pub struct KindPickerView<'a> {
    pub rect: Rect,
    pub query: Rect,
    pub typed: &'a str,
    pub tiles: KindsBar<'a>,
}

/// The tile of a new pane of a kind.
pub struct KindButton<'a> {
    pub label: &'a str,
    pub icon: &'a PanelIcon,
    pub rect: Rect,
}

/// The window's own buttons, as painted.
pub struct WindowButtons {
    /// What is seen of each: lit under the pointer, with its drawing in
    /// the middle.
    pub rects: [Rect; 3],
    pub maximized: bool,
    /// The one under the pointer.
    pub hovered: Option<usize>,
}

/// A menu over everything: its box, its rows and the one selected.
pub struct MenuView<'a> {
    pub rect: Rect,
    pub rows: &'a [MenuRowView<'a>],
    pub selected: Option<usize>,
}

/// A row of a menu: what it says, a tag at its right (what it is), whether
/// it is a heading, whether it is the current one (a dot) and its place.
pub struct MenuRowView<'a> {
    pub label: &'a str,
    pub tag: &'a str,
    pub is_heading: bool,
    pub is_current: bool,
    pub rect: Rect,
}

/// The frames along the edges of the pane a dragged one is over, `band`
/// deep, and the half-discs hanging from their middle, which put it along
/// the whole row: on which edges, and the one under the pointer.
#[derive(Debug, Clone, Copy)]
pub struct FrameKnobs {
    pub pane: Rect,
    /// Which of [`Edge::ALL`] have one.
    pub shown: [bool; 4],
    pub band: f64,
    pub hovered: Option<Edge>,
}

/// What the host paints over the panes.
#[derive(Default)]
pub struct Overlays<'a> {
    /// Where a pane being dragged would go.
    pub drop_preview: Option<Rect>,
    /// The holes of the tiling, each with a `+` to put a pane in it, and
    /// whether the pointer is on it.
    pub holes: &'a [(Rect, bool)],
    /// In the holes, the arrows from the sides that can take them, pointing
    /// in, and whether the pointer is on each.
    pub hole_arrows: &'a [(Edge, Rect, bool)],
    /// The half-discs of the frames of the pane a dragged one is over.
    pub frame_knobs: Option<FrameKnobs>,
    /// Held still a moment while dragging, how the other panes would end.
    pub drop_outlines: &'a [Rect],
    /// While dragging a pane, the panes' area, veiled so that what shows
    /// where it would go stands out.
    pub drag_veil: Option<Rect>,
    /// A swap: where the sign of two turning arrows goes in each pane.
    pub swap_signs: &'a [Rect],
    /// A new pane in the place of another, which closes: where its bin goes.
    pub trash_sign: Option<Rect>,
    /// The button of a pane's bar under the pointer, by pane.
    pub hovered_bar_button: Option<(usize, BarButton)>,
    /// The bars of tabs: the projects, and the workspaces of the one in
    /// front.
    pub tab_bars: Vec<TabBar<'a>>,
    /// The side bar, with the tabs at the side.
    pub side_bar: Option<SideBar<'a>>,
    pub kinds_bar: Option<KindsBar<'a>>,
    /// The list of new panes, in the middle of an empty workspace.
    pub new_pane_list: Option<MenuView<'a>>,
    pub kind_picker: Option<KindPickerView<'a>>,
    pub menu: Option<MenuView<'a>>,
    /// What the window tells the user, and the area it goes over.
    pub notice: Option<(&'a str, Rect)>,
    /// A question over everything, which takes the pointer and the keys.
    pub alert: Option<AlertView<'a>>,
    /// The cells of the corner at the left of the bar on top, by what is
    /// seen of each.
    pub corner: &'a [(CornerCell, Rect)],
    /// The button of the corner under the pointer, and what of it is lit.
    pub hovered_corner: Option<(CornerButton, Rect)>,
    /// What paints the window, for the button of the theme.
    pub theme: ThemeChoice,
    /// The grid and the side of its cells, when they are shown over the
    /// window.
    pub cell_grid: Option<(Rect, u32)>,
    /// The window's buttons, when telier draws its own frame.
    pub window_buttons: Option<WindowButtons>,
    pub floating: FloatingLayer,
    /// The keys move among the panes: the others are veiled, and the frame
    /// of the focused one is thicker.
    pub navigating: bool,
    /// While navigating, the hole chosen instead of a pane.
    pub chosen_hole: Option<Rect>,
    /// The radius of the round corners of the panes and of the tab in
    /// front, in pixels; none, square.
    pub corner_radius: u32,
    pub palette: Palette,
}

/// The panes that float, at the end of the list of panes.
#[derive(Default, Clone, Copy)]
pub struct FloatingLayer {
    /// The index of the first.
    pub first: Option<usize>,
    /// A modal one, and the area it shades under it.
    pub modal: Option<(usize, Rect)>,
}

/// Paints a window of `size` pixels into `pixels`: each pane in its
/// rectangle, with its bar on top and its frame under it, a frame `border`
/// wide around `focus`, and the `overlays`.
pub fn paint_window(
    pixels: &mut [u32],
    (width, height): (u32, u32),
    panes: &[PaneView],
    focus: Option<usize>,
    border: u32,
    pane_bar: &PaneBarStyle,
    overlays: &Overlays,
) {
    let palette = &overlays.palette;
    let (width, height) = (width as usize, height as usize);
    assert!(pixels.len() >= width * height, "buffer smaller than the window");
    pixels.fill(palette.window);
    let mut window = Pixels { pixels, width, height };
    let fits = window.fits();
    let first_floating = overlays.floating.first.unwrap_or(panes.len()).min(panes.len());
    let (tiled, floating) = panes.split_at(first_floating);
    let radius = overlays.corner_radius;
    let corners_of = |window: &Pixels, panes: &[PaneView]| -> Vec<Vec<u32>> {
        panes.iter().map(|pane| window.corners(pane.rect, radius, Corners::ALL)).collect()
    };
    let round = |window: &mut Pixels, panes: &[PaneView], under: &[Vec<u32>]| {
        for (pane, under) in panes.iter().zip(under).filter(|(pane, _)| fits(&pane.rect)) {
            window.round_corners(pane.rect, radius, Corners::ALL, under);
        }
    };
    let under_tiled = corners_of(&window, tiled);
    paint_panes(&mut window, tiled, pane_bar, palette);
    if let Some(font) = pane_bar.font {
        paint_pane_bars(&mut window, tiled, focus, pane_bar.height, font, palette, overlays.hovered_bar_button);
    }
    round(&mut window, tiled, &under_tiled);
    let focused = focus.and_then(|index| tiled.get(index)).filter(|pane| fits(&pane.rect));
    if overlays.navigating {
        // What is chosen stands out from the panes, shaded.
        let chosen = overlays.chosen_hole.or(focused.map(|pane| pane.rect));
        for other in tiled.iter().filter(|other| Some(other.rect) != chosen && fits(&other.rect)) {
            window.tint(other.rect, palette.window, floating::MODAL_SHADE);
        }
        if let Some(pane) = focused.filter(|_| overlays.chosen_hole.is_none()) {
            window.rounded_outline(pane.rect, border * 3, radius, |_| palette.accent);
        }
    }
    for (index, pane) in floating.iter().enumerate().map(|(offset, pane)| (first_floating + offset, pane)) {
        if let Some((_, shaded)) = overlays.floating.modal.filter(|(modal, _)| *modal == index) {
            window.tint(shaded, palette.window, floating::MODAL_SHADE);
        }
        let only = |chosen: Option<usize>| (chosen == Some(index)).then_some(0);
        let alone = std::slice::from_ref(pane);
        let under = corners_of(&window, alone);
        paint_panes(&mut window, alone, pane_bar, palette);
        if let Some(font) = pane_bar.font {
            paint_pane_bars(
                &mut window,
                alone,
                only(focus),
                pane_bar.height,
                font,
                palette,
                overlays.hovered_bar_button.filter(|(hovered, _)| *hovered == index).map(|(_, button)| (0, button)),
            );
        }
        round(&mut window, alone, &under);
        // Its outline sets it apart from what is under it; beside its bar,
        // lit as the bar is when it has the focus.
        if fits(&pane.rect) {
            let bar = if pane.has_bar && focus == Some(index) { pane_bar.height.min(pane.rect.height) } else { 0 };
            let bar_bottom = pane.rect.y + bar;
            let color = |row: u32| match row < bar_bottom {
                true => {
                    pixel_canvas::blend(palette.line, palette.focus, light_at(ACTIVE_LIGHT, bar_bottom - 1 - row, bar))
                }
                false => palette.line,
            };
            window.rounded_outline(pane.rect, border, radius, color);
        }
    }
    for tab_bar in overlays.tab_bars.iter().filter(|tab_bar| fits(&tab_bar.rect)) {
        paint_tab_bar(&mut window, tab_bar, (border, radius), pane_bar.font, palette);
    }
    if let Some(side_bar) = overlays.side_bar.as_ref().filter(|side| fits(&side.rect)) {
        paint_side_bar(&mut window, side_bar, (border, radius), pane_bar.font, palette);
    }
    if let Some(kinds_bar) = overlays.kinds_bar.as_ref().filter(|bar| fits(&bar.rect)) {
        paint_kinds_bar(&mut window, kinds_bar, pane_bar.font, palette);
    }
    if let Some(list) = overlays.new_pane_list.as_ref().filter(|list| fits(&list.rect)) {
        paint_menu(&mut window, list, pane_bar.font, palette);
    }
    // A hole looks like an empty pane, with its `+`: no outline, as panes
    // have none, so that the dividers beside it look as wide as others.
    for &(hole, hovered) in overlays.holes.iter().filter(|(hole, _)| fits(hole)) {
        window.fill(hole, palette.pane_background);
        let plus = window_layout::hole_plus(hole, pane_bar.height);
        let thickness = (pane_bar.height / 14).max(1);
        let color = if hovered { palette.accent } else { palette.bar_dim };
        window.fill(Rect { y: plus.y + plus.height / 2 - thickness / 2, height: thickness, ..plus }, color);
        window.fill(Rect { x: plus.x + plus.width / 2 - thickness / 2, width: thickness, ..plus }, color);
    }
    if let Some(hole) = overlays.chosen_hole.filter(|hole| overlays.navigating && fits(hole)) {
        window.rounded_outline(hole, border * 3, radius, |_| palette.accent);
    }
    for &(edge, arrow, hovered) in overlays.hole_arrows.iter().filter(|(_, arrow, _)| fits(arrow)) {
        let color = if hovered { palette.accent } else { palette.bar_dim };
        paint_arrow_in(&mut window, arrow, edge, border, color);
    }
    if let Some(area) = overlays.drag_veil.filter(|area| fits(area)) {
        window.tint(area, palette.window, 170);
    }
    if let Some(knobs) = overlays.frame_knobs.filter(|knobs| fits(&knobs.pane)) {
        for (edge, shown) in Edge::ALL.into_iter().zip(knobs.shown) {
            let depth = knobs.pane.frame_depth(edge, knobs.band);
            let share = depth / knobs.pane.length_along(edge.direction()).max(1) as f64;
            window.tint(knobs.pane.part_on(edge, share), palette.drop_frame, 70);
            if !shown {
                continue;
            }
            let (centre, radius) = knobs.pane.frame_knob(edge, knobs.band);
            let alpha = if knobs.hovered == Some(edge) { 150 } else { 60 };
            window.tint_half_disc(centre, radius, edge, palette.drop_knob, alpha);
        }
    }
    // Inside the panes' own frames, and faintly filled, so as not to be
    // taken for them.
    let dash = (pane_bar.height / 4).max(2);
    let inset = 3 * border;
    for outline in overlays.drop_outlines.iter().filter(|outline| fits(outline)) {
        if outline.width <= 2 * inset || outline.height <= 2 * inset {
            continue;
        }
        let inner = Rect {
            x: outline.x + inset,
            y: outline.y + inset,
            width: outline.width - 2 * inset,
            height: outline.height - 2 * inset,
        };
        window.tint(inner, palette.drop_outline, 25);
        window.dashed_outline(inner, border, dash, palette.drop_outline);
    }
    if let Some(preview) = overlays.drop_preview.filter(|preview| fits(preview)) {
        window.tint(preview, palette.drop_preview, 90);
        window.outline(preview, 2 * border, palette.drop_preview);
    }
    for &sign in overlays.swap_signs.iter().filter(|sign| fits(sign)) {
        paint_swap_sign(&mut window, sign, border, palette.drop_preview);
    }
    if let Some(sign) = overlays.trash_sign.filter(|sign| fits(sign)) {
        paint_trash_sign(&mut window, sign, border, palette.error);
    }
    // A button under the pointer, a step lighter than the bar.
    let lit = highlight(palette.window, palette.bar_foreground);
    if let Some((_, hovered)) = overlays.hovered_corner.filter(|(_, rect)| fits(rect)) {
        window.fill(hovered, lit);
    }
    for &(cell, rect) in overlays.corner.iter().filter(|(_, rect)| fits(rect)) {
        let under = match overlays.hovered_corner.is_some_and(|(button, _)| cell == CornerCell::Button(button)) {
            true => lit,
            false => palette.window,
        };
        paint_corner_cell(&mut window, (cell, rect), (overlays.theme, under), palette);
    }
    if let Some(buttons) = overlays.window_buttons.as_ref().filter(|buttons| buttons.rects.iter().all(&fits)) {
        paint_window_buttons(&mut window, buttons, palette);
    }
    if let Some(picker) = overlays.kind_picker.as_ref().filter(|picker| fits(&picker.rect)) {
        paint_kind_picker(&mut window, picker, pane_bar.font, palette);
    }
    if let Some(menu) = overlays.menu.as_ref().filter(|menu| fits(&menu.rect)) {
        paint_menu(&mut window, menu, pane_bar.font, palette);
    }
    if let Some((text, area)) = overlays.notice.filter(|(_, area)| fits(area)) {
        paint_notice(&mut window, text, area, border, pane_bar.font, palette);
    }
    if let Some(alert) = overlays.alert.as_ref().filter(|alert| fits(&alert.place.rect)) {
        let whole = Rect { x: 0, y: 0, width: width as u32, height: height as u32 };
        paint_alert(&mut window, alert, whole, border, pane_bar.font, palette);
    }
    if let Some(grid) = overlays.cell_grid {
        paint_cell_grid(&mut window, grid, palette);
    }
}

fn paint_panes(window: &mut Pixels, panes: &[PaneView], pane_bar: &PaneBarStyle, palette: &Palette) {
    let fits = window.fits();
    for pane in panes.iter().filter(|pane| fits(&pane.rect)) {
        let rect = pane.rect;
        let bar_height = if pane.has_bar { pane_bar.height.min(rect.height) } else { 0 };
        window.fill(Rect { height: bar_height, ..rect }, palette.bar);
        let (frame_width, frame_height) = pane.frame.unwrap_or((0, 0));
        let columns = (frame_width as usize).min(rect.width as usize);
        let left = rect.x as usize;
        for frame_row in 0..(rect.height - bar_height) as usize {
            let window_row = rect.y as usize + bar_height as usize + frame_row;
            let start = window_row * window.width + left;
            let row = &mut window.pixels[start..start + rect.width as usize];
            let frame_start = frame_row * frame_width as usize;
            if frame_row < frame_height as usize && frame_start + columns <= pane.pixels.len() {
                row[..columns].copy_from_slice(&pane.pixels[frame_start..frame_start + columns]);
                row[columns..].fill(palette.pane_background);
            } else {
                row.fill(palette.pane_background);
            }
        }
    }
}

fn paint_pane_bars(
    window: &mut Pixels,
    panes: &[PaneView],
    focus: Option<usize>,
    bar_height: u32,
    (font, size): (&dyn Typeface, f32),
    palette: &Palette,
    hovered: Option<(usize, BarButton)>,
) {
    let fits = window.fits();
    let padding = (bar_height as f32 * 0.4).round() as i32;
    let text_baseline = centred_baseline(font, size, bar_height as i32);
    // The drawings go at the height of the letters, lower than the middle.
    let lower = (letters_middle(font, size, bar_height) - bar_height as f32 / 2.0).round().max(0.0) as u32;
    let with_bars =
        panes.iter().enumerate().filter(|(_, pane)| pane.has_bar && fits(&pane.rect) && pane.rect.height >= bar_height);
    for (index, pane) in with_bars {
        if Some(index) == focus {
            // Lit from the pane below, like the tab in front.
            window.light(Rect { height: bar_height, ..pane.rect }, Edge::Bottom, palette.focus);
        }
        let (menu, close) =
            (bar_button(pane.rect, bar_height, BarButton::Menu), bar_button(pane.rect, bar_height, BarButton::Close));
        if let Some((_, button)) = hovered.filter(|(hovered, _)| *hovered == index) {
            let rect = match button {
                BarButton::Control(position) => {
                    let end =
                        bar_end(pane.rect, bar_height, (pane.has_menu, pane.tag, pane.pin.is_some()), (font, size));
                    window_layout::control_button(pane.rect, bar_height, end.controls_right, position)
                }
                BarButton::Pin => {
                    let end =
                        bar_end(pane.rect, bar_height, (pane.has_menu, pane.tag, pane.pin.is_some()), (font, size));
                    end.pin.unwrap_or_default()
                }
                _ => bar_button(pane.rect, bar_height, button),
            };
            window.fill(rect, highlight(palette.bar, palette.bar_foreground));
        }
        if pane.has_menu {
            paint_menu_button(window, Rect { y: menu.y + lower, ..menu }, palette);
        }
        let mut canvas = window.canvas();
        let color = if Some(index) == focus { palette.bar_foreground } else { palette.bar_dim };
        let end = bar_end(pane.rect, bar_height, (pane.has_menu, pane.tag, pane.pin.is_some()), (font, size));
        if let (Some(tag), Some(placed)) = (pane.tag, &end.tag) {
            paint_pane_tag(&mut canvas, tag, placed, (pane.rect.y, bar_height), (font, size), palette);
        }
        // The controls, each drawing at half its square, lit in the accent
        // when on.
        for (position, (icon, on)) in pane.controls.iter().enumerate() {
            let button = window_layout::control_button(pane.rect, bar_height, end.controls_right, position);
            let side = button.width as f32 / 2.0;
            let corner = (button.x as f32 + side / 2.0, (button.y + lower) as f32 + side / 2.0);
            let ink = if *on { palette.accent } else { palette.bar_dim };
            paint_panel_icon(&mut canvas, icon, corner, side, ink);
        }
        let controls_left = match pane.controls.len() {
            0 => end.controls_right,
            count => window_layout::control_button(pane.rect, bar_height, end.controls_right, count - 1).x,
        };
        let title_end = controls_left as i32 - if pane.controls.is_empty() { 0 } else { padding / 2 };
        let text = fit_text(font, size, pane.title, title_end.min(end.title_end) - end.left);
        canvas.text(font, size, end.left, pane.rect.y as i32 + text_baseline, color, &text);
        centred_text(&mut canvas, (font, size), close, palette.bar_dim, "×");
        if let (Some(pin), Some(pinned)) = (end.pin, pane.pin) {
            paint_pushpin(
                window,
                Rect { y: pin.y + lower, ..pin },
                if pinned { palette.accent } else { palette.bar_dim },
            );
        }
    }
}

/// Where the middle of the letters goes to the eye, from the top of a bar
/// `height` high: between that of the capitals and that of the small ones.
fn letters_middle(font: &dyn Typeface, size: f32, height: u32) -> f32 {
    let tall = |letter| font.letter_height(letter, size);
    centred_baseline(font, size, height as i32) as f32 - (tall('H') + tall('x')) / 4.0
}

/// The pane's name and its drawing, as placed on its bar.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedTag {
    name: String,
    name_x: i32,
    icon_x: Option<i32>,
}

/// What goes at the right of a pane's bar, from close leftwards: its name
/// with the drawing of its kind, the pushpin if it can be pinned, and the
/// controls; and where the title starts and has to end.
#[derive(Debug, Clone, PartialEq)]
pub struct BarEnd {
    pub left: i32,
    pub title_end: i32,
    tag: Option<PlacedTag>,
    pub pin: Option<Rect>,
    /// Where the controls end on the right.
    pub controls_right: u32,
}

/// [`BarEnd`] of the bar of a pane at `rect`, `bar_height` high, with its
/// menu, its tag and its pushpin if it has them. The name takes a third of
/// the room at most unless it is short.
pub fn bar_end(
    rect: Rect,
    bar_height: u32,
    (has_menu, tag, pinnable): (bool, Option<PaneTag>, bool),
    (font, size): (&dyn Typeface, f32),
) -> BarEnd {
    let padding = (bar_height as f32 * 0.4).round() as i32;
    let (menu, close) = (bar_button(rect, bar_height, BarButton::Menu), bar_button(rect, bar_height, BarButton::Close));
    let left = if has_menu { menu.right() as i32 + padding / 3 } else { rect.x as i32 + padding };
    let end = close.x as i32 - padding / 2;
    let room = (end - left).max(0);
    let gap = (size * 0.35).round() as i32;
    let placed = tag.and_then(|tag| {
        let name = fit_text(font, size, tag.name, (room / 3).max((size * 4.0) as i32).min(room));
        if name.is_empty() {
            return None;
        }
        let name_x = end - Canvas::text_width(font, size, &name);
        let icon_x = name_x - gap - (size * 1.1).round() as i32;
        Some(PlacedTag { name, name_x, icon_x: (tag.icon.is_some() && icon_x >= left).then_some(icon_x) })
    });
    let after_tag = match &placed {
        Some(placed) => placed.icon_x.unwrap_or(placed.name_x) - gap,
        None => end + padding / 2,
    };
    let pin = pinnable.then(|| Rect { x: (after_tag.max(0) as u32).saturating_sub(close.width), ..close });
    let controls_right = pin.map_or(after_tag.max(0) as u32, |pin| pin.x);
    let title_end = controls_right as i32 - if placed.is_some() || pinnable { gap } else { padding / 2 };
    BarEnd { left, title_end, tag: placed, pin, controls_right }
}

/// Paints the tag as [`bar_end`] placed it on a bar (its top and height).
fn paint_pane_tag(
    canvas: &mut Canvas,
    tag: PaneTag,
    placed: &PlacedTag,
    (top, height): (u32, u32),
    (font, size): (&dyn Typeface, f32),
    palette: &Palette,
) {
    let baseline = top as i32 + centred_baseline(font, size, height as i32);
    canvas.text(font, size, placed.name_x, baseline, palette.bar_dim, &placed.name);
    if let (Some(icon), Some(icon_x)) = (tag.icon, placed.icon_x) {
        let side = (size * 1.1).round();
        let icon_y = top as f32 + (letters_middle(font, size, height) - side / 2.0).round();
        paint_panel_icon(canvas, icon, (icon_x as f32, icon_y), side, palette.bar_dim);
    }
}

#[cfg(test)]
mod tests;
