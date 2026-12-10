use super::*;

mod framing;
mod layout;
mod neighbours;
mod removing;

const AREA: Rect = Rect { x: 0, y: 0, width: 300, height: 120 };
const ROOM: LayoutArea = LayoutArea { area: AREA, divider: 0, minimum: 0, snap: 0 };

fn room(area: Rect, divider: u32, minimum: u32) -> LayoutArea {
    LayoutArea { area, divider, minimum, snap: 0 }
}

/// `count` columns of the same width.
fn columns(count: u32) -> Tiling<u32> {
    let width = 1.0 / count as f64;
    let tiles = (0..count)
        .map(|leaf| {
            let left = leaf as f64 * width;
            let right = if leaf + 1 == count { 1.0 } else { (leaf + 1) as f64 * width };
            Tile { leaf: Some(leaf), bounds: Bounds { left, right, top: 0.0, bottom: 1.0 }, pinned: None }
        })
        .collect();
    Tiling::from_tiles(tiles, &[]).unwrap()
}

fn rect_of(tiling: &Tiling<u32>, leaf: u32) -> Rect {
    tiling.rects(ROOM).into_iter().find(|(shown, _)| *shown == leaf).unwrap().1
}

fn covers(tiling: &Tiling<u32>) -> bool {
    cover_the_area(tiling.tiles().iter().map(|tile| &tile.bounds))
}

#[test]
fn columns_take_half_of_the_one_there() {
    let mut tiling = Tiling::default();
    tiling.insert_column(0, 5);
    assert_eq!(tiling.rects(ROOM), vec![(0, AREA)]);
    tiling.insert_column(1, usize::MAX);
    tiling.insert_column(2, 0);
    assert_eq!(tiling.leaves(), vec![2, 0, 1]);
    let widths: Vec<u32> = tiling.rects(ROOM).iter().map(|(_, rect)| rect.width).collect();
    assert_eq!(widths, vec![75, 75, 150]);
}

#[test]
fn dividers_leave_room_between_panes() {
    let tiling = columns(3);
    let rects = tiling.rects(room(Rect { width: 306, ..AREA }, 6, 0));
    for pair in rects.windows(2) {
        assert_eq!(pair[0].1.right() + 6, pair[1].1.x);
    }
    assert_eq!(rects.last().unwrap().1.right(), 306);
    assert_eq!(tiling.dividers(room(AREA, 6, 0)).len(), 2);
    assert!(Tiling::<u32>::default().rects(room(AREA, 6, 0)).is_empty());
}

#[test]
fn beside_takes_half_of_the_target() {
    let mut tiling = columns(2);
    assert!(tiling.insert_beside(2, 1, Edge::Bottom));
    assert_eq!(rect_of(&tiling, 1), Rect { x: 150, y: 0, width: 150, height: 60 });
    assert_eq!(rect_of(&tiling, 2), Rect { x: 150, y: 60, width: 150, height: 60 });
    assert!(!tiling.insert_beside(9, 42, Edge::Left));
}

#[test]
fn moving_and_swapping() {
    let mut tiling = columns(3);
    assert!(tiling.move_to(0, Target::Pane(2), Arrival::Beside(Edge::Top)));
    assert_eq!(tiling.leaves(), vec![1, 0, 2]);
    assert_eq!((rect_of(&tiling, 0).y, rect_of(&tiling, 2).y), (0, 60));
    assert!(!tiling.move_to(1, Target::Pane(1), Arrival::Swap));
    assert!(tiling.move_to(1, Target::Pane(2), Arrival::Swap));
    assert_eq!(tiling.leaves(), vec![2, 0, 1]);
    assert!(covers(&tiling));
}

/// Tiles from their leaves and sides.
fn tiling_of(tiles: &[(u32, [f64; 4])]) -> Tiling<u32> {
    let tiles = tiles
        .iter()
        .map(|&(leaf, [left, top, right, bottom])| Tile {
            leaf: Some(leaf),
            bounds: Bounds { left, top, right, bottom },
            pinned: None,
        })
        .collect();
    Tiling::from_tiles(tiles, &[]).unwrap()
}

#[test]
fn a_pinned_pane_keeps_its_pixels() {
    let mut tiling = columns(2);
    assert!(tiling.set_pinned(0, Some((60, 120))));
    assert_eq!(rect_of(&tiling, 0).width, 60);
    // Wider: only the other one grows.
    let wide = Rect { width: 600, ..AREA };
    assert_eq!(tiling.rects(room(wide, 0, 0))[0].1.width, 60);
    // Too wide for the area: the others keep the minimum.
    tiling.set_pinned(0, Some((1000, 120)));
    assert_eq!(tiling.rects(room(AREA, 0, 40))[0].1.width, 260);
    // Dragging its divider pins it at its new width.
    tiling.set_pinned(0, Some((60, 120)));
    let divider = tiling.dividers(ROOM).remove(0);
    tiling.drag(&divider.handle, room(AREA, 0, 10), 90.0, 0.0);
    assert_eq!((tiling.pinned(0), rect_of(&tiling, 0).width), (Some((90, 120)), 90));
    // Unpinned, nothing moves, also at another size.
    let shown = tiling.rects(room(wide, 0, 0));
    tiling.rebase(room(wide, 0, 0));
    tiling.set_pinned(0, None);
    assert_eq!(tiling.rects(room(wide, 0, 0)), shown);
    tiling.set_pinned(0, Some((90, 120)));
    // A pin stays with its place when swapped, and goes when moved.
    tiling.swap(0, 1);
    assert_eq!(tiling.pinned(1), Some((90, 120)));
}

#[test]
fn dragging_keeps_a_minimum_and_only_moves_its_run() {
    let mut tiling = columns(2);
    let divider = tiling.dividers(ROOM).remove(0);
    tiling.drag(&divider.handle, room(AREA, 0, 10), 0.0, 0.0);
    assert_eq!(rect_of(&tiling, 0).width, 10);
    tiling.drag(&divider.handle, room(AREA, 0, 10), 300.0, 0.0);
    assert_eq!(rect_of(&tiling, 0).width, 290);
}

#[test]
fn a_pane_with_a_least_width_keeps_it_when_dragged() {
    let mut tiling = columns(2);
    tiling.set_least_width(1, 100);
    let divider = tiling.dividers(ROOM).remove(0);
    tiling.drag(&divider.handle, room(AREA, 0, 10), 300.0, 0.0);
    assert_eq!(rect_of(&tiling, 1).width, 100);
    tiling.drag(&divider.handle, room(AREA, 0, 10), 0.0, 0.0);
    assert_eq!(rect_of(&tiling, 0).width, 10);
    tiling.set_least_width(1, 0);
    tiling.drag(&divider.handle, room(AREA, 0, 10), 300.0, 0.0);
    assert_eq!(rect_of(&tiling, 1).width, 10);
}

/// A number from `seed`, changing it: a small generator, the same each run.
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *seed >> 33
}

#[test]
fn any_changes_leave_no_gap_and_no_overlap() {
    let edges = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];
    let mut seed = 7;
    let mut tiling = Tiling::default();
    let mut new_leaf = 0;
    for step in 0..3000 {
        let leaves = tiling.leaves();
        let pick = |seed: &mut u64| leaves.get(next(seed) as usize % leaves.len().max(1)).copied();
        let edge = edges[next(&mut seed) as usize % 4];
        match next(&mut seed) % 7 {
            0 if leaves.len() > 1 => {
                tiling.remove(pick(&mut seed).unwrap());
            }
            1 | 2 if leaves.len() > 1 => {
                let (leaf, pane) = (pick(&mut seed).unwrap(), pick(&mut seed).unwrap());
                // Now and then at a hole.
                let target = match tiling.holes().first() {
                    Some(&hole) if next(&mut seed).is_multiple_of(3) => Target::Hole(hole),
                    _ => Target::Pane(pane),
                };
                let (first, last) = (Target::Pane(pick(&mut seed).unwrap()), Target::Pane(pick(&mut seed).unwrap()));
                let joins = next(&mut seed).is_multiple_of(2);
                let arrival = match next(&mut seed) % 3 {
                    0 => Arrival::Swap,
                    _ => Arrival::Framed(Frame { edge, first, last, joins }),
                };
                tiling.move_to(leaf, target, arrival);
            }
            3 if leaves.len() > 1 => {
                let (leaf, target) = (pick(&mut seed).unwrap(), pick(&mut seed).unwrap());
                tiling.move_to(leaf, Target::Pane(target), Arrival::Beside(edge));
            }
            4 if !leaves.is_empty() => {
                // Now and then a pin, so that they are dragged and moved too.
                if next(&mut seed).is_multiple_of(3) {
                    tiling.toggle_pinned(pick(&mut seed).unwrap(), room(AREA, 0, 4));
                }
                let dividers = tiling.dividers(ROOM);
                if let Some(divider) = dividers.get(next(&mut seed) as usize % dividers.len().max(1)) {
                    tiling.drag(&divider.handle, room(AREA, 0, 4), (next(&mut seed) % 300) as f64, 0.0);
                }
            }
            5 if leaves.len() < 12 => {
                new_leaf += 1;
                match pick(&mut seed) {
                    Some(target) => tiling.insert_beside(100 + new_leaf, target, edge),
                    None => {
                        tiling.insert_column(100 + new_leaf, 0);
                        true
                    }
                };
            }
            _ if leaves.len() < 12 => {
                new_leaf += 1;
                match tiling.holes().first() {
                    Some(&hole) => assert!(tiling.insert_at(100 + new_leaf, Target::Hole(hole), Arrival::Swap)),
                    None => tiling.insert_column(100 + new_leaf, next(&mut seed) as usize % 4),
                }
            }
            _ => {}
        }
        assert!(tiling.is_empty() || covers(&tiling), "a gap or an overlap: {:?}", tiling.tiles());
        // Laid out, too, whatever the pins, now and then.
        if step % 10 != 0 {
            continue;
        }
        let shown = tiling
            .rects(ROOM)
            .into_iter()
            .map(|(_, rect)| rect)
            .chain(tiling.hole_rects(ROOM).into_iter().map(|(_, rect)| rect));
        let pixels: u32 = shown.map(|rect| rect.width * rect.height).sum();
        assert!(tiling.is_empty() || pixels == AREA.width * AREA.height, "laid out badly: {:?}", tiling.tiles());
    }
}

#[test]
fn a_new_pane_arrives_as_a_moved_one() {
    let tiling = columns(2);
    let framed =
        Arrival::Framed(Frame { edge: Edge::Top, first: Target::Pane(0), last: Target::Pane(1), joins: false });
    let arrived = tiling.arrived(9, Target::Pane(0), framed).unwrap();
    assert_eq!(rect_of(&arrived, 9), Rect { x: 0, y: 0, width: 300, height: 60 });
    assert_eq!(
        tiling.preview(9, Target::Pane(1), Arrival::Swap, ROOM),
        Some(Rect { x: 225, y: 0, width: 75, height: 120 })
    );
}

#[test]
fn a_double_click_on_a_divider_evens_out_its_row() {
    // A B C D over E: A wide, then even, and E stays; a pinned one keeps
    // its width.
    let mut tiling = tiling_of(&[
        (0, [0.0, 0.0, 0.4, 0.5]),
        (1, [0.4, 0.0, 0.6, 0.5]),
        (2, [0.6, 0.0, 0.8, 0.5]),
        (3, [0.8, 0.0, 1.0, 0.5]),
        (4, [0.0, 0.5, 1.0, 1.0]),
    ]);
    let between = |tiling: &Tiling<u32>| {
        tiling.dividers(ROOM).into_iter().find(|divider| divider.direction == Direction::Columns).unwrap().handle
    };
    tiling.equalize(&between(&tiling), ROOM);
    let widths = |tiling: &Tiling<u32>| -> Vec<u32> { (0..4).map(|leaf| rect_of(tiling, leaf).width).collect() };
    assert_eq!(widths(&tiling), [75, 75, 75, 75]);
    assert_eq!(rect_of(&tiling, 4).width, 300);
    tiling.set_pinned(0, Some((120, 60)));
    tiling.equalize(&between(&tiling), ROOM);
    assert_eq!(widths(&tiling), [120, 60, 60, 60]);
    assert!(covers(&tiling));
}

#[test]
fn a_divider_moves_only_its_sides_whatever_is_pinned() {
    // On the left, 0 and 1 pinned 40 pixels high with a hole between them;
    // on the right, 2 over 3. Dragging the divider over 1 up, as far as the
    // hole's minimum, changes only 1 and the hole.
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let third = 1.0 / 3.0;
    let tiles = vec![
        Tile { leaf: Some(0), bounds: bounds(0.0, 0.0, 0.5, third), pinned: Some((150, 40)) },
        Tile { leaf: None, bounds: bounds(0.0, third, 0.5, 2.0 * third), pinned: None },
        Tile { leaf: Some(1), bounds: bounds(0.0, 2.0 * third, 0.5, 1.0), pinned: Some((150, 40)) },
        Tile { leaf: Some(2), bounds: bounds(0.5, 0.0, 1.0, 0.5), pinned: None },
        Tile { leaf: Some(3), bounds: bounds(0.5, 0.5, 1.0, 1.0), pinned: None },
    ];
    let mut tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    let above_one = tiling
        .dividers(ROOM)
        .into_iter()
        .find(|divider| divider.direction == Direction::Rows && divider.rect.x == 0 && divider.rect.y > 60)
        .unwrap();
    tiling.drag(&above_one.handle, room(AREA, 0, 10), 20.0, 0.0);
    assert_eq!(rect_of(&tiling, 1), Rect { x: 0, y: 50, width: 150, height: 70 });
    assert_eq!(tiling.pinned(1), Some((150, 70)));
    assert_eq!(rect_of(&tiling, 0), Rect { x: 0, y: 0, width: 150, height: 40 });
    assert_eq!(rect_of(&tiling, 2), Rect { x: 150, y: 0, width: 150, height: 60 });
    tiling.drag(&above_one.handle, room(AREA, 0, 10), 100.0, 0.0);
    assert_eq!(rect_of(&tiling, 1), Rect { x: 0, y: 100, width: 150, height: 20 });
    assert_eq!(rect_of(&tiling, 3), Rect { x: 150, y: 60, width: 150, height: 60 });
}

#[test]
fn a_divider_let_go_near_the_line_that_goes_on_from_it_joins_it() {
    // Two columns, split at 0.5 on the left and at 0.55 on the right: let
    // go within reach, the left one goes onto the right one's line, and
    // from then on both move as one.
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let tiles = vec![
        Tile { leaf: Some(0), bounds: bounds(0.0, 0.0, 0.5, 0.5), pinned: None },
        Tile { leaf: Some(1), bounds: bounds(0.0, 0.5, 0.5, 1.0), pinned: None },
        Tile { leaf: Some(2), bounds: bounds(0.5, 0.0, 1.0, 0.55), pinned: None },
        Tile { leaf: Some(3), bounds: bounds(0.5, 0.55, 1.0, 1.0), pinned: None },
    ];
    let mut tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    let left_rows = |tiling: &Tiling<u32>| {
        tiling.dividers(ROOM).into_iter().find(|divider| divider.direction == Direction::Rows && divider.rect.x == 0)
    };
    let handle = left_rows(&tiling).unwrap().handle;
    // 60 and 66 pixels: too far for a reach of 4, near enough for 8.
    tiling.drag(&handle, ROOM, 60.0, 4.0);
    assert_ne!(rect_of(&tiling, 0).height, rect_of(&tiling, 2).height);
    tiling.drag(&handle, ROOM, 60.0, 8.0);
    assert_eq!(rect_of(&tiling, 0).height, rect_of(&tiling, 2).height);
    let joined = left_rows(&tiling).unwrap();
    assert_eq!(joined.rect.width, AREA.width);
    tiling.drag(&joined.handle, ROOM, 30.0, 0.0);
    assert_eq!((rect_of(&tiling, 0).height, rect_of(&tiling, 2).height), (30, 30));
}

#[test]
fn alone_a_divider_moves_only_the_piece_that_leaves_no_hole() {
    // Two by two: alone, the divider between 0 and 2 moves only them, and
    // 1 and 3 stay; let go near, it joins the line again.
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let tiles = vec![
        Tile { leaf: Some(0), bounds: bounds(0.0, 0.0, 0.5, 0.5), pinned: None },
        Tile { leaf: Some(1), bounds: bounds(0.5, 0.0, 1.0, 0.5), pinned: None },
        Tile { leaf: Some(2), bounds: bounds(0.0, 0.5, 0.5, 1.0), pinned: None },
        Tile { leaf: Some(3), bounds: bounds(0.5, 0.5, 1.0, 1.0), pinned: None },
    ];
    let mut tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    let rows = |tiling: &Tiling<u32>| {
        tiling.dividers(ROOM).into_iter().find(|divider| divider.direction == Direction::Rows).unwrap().handle
    };
    let alone = tiling.alone_at(&rows(&tiling), ROOM, 10.0);
    tiling.drag(&alone, ROOM, 40.0, 0.0);
    assert_eq!((rect_of(&tiling, 0).height, rect_of(&tiling, 1).height), (40, 60));
    tiling.drag(&alone, ROOM, 55.0, 8.0);
    assert_eq!((rect_of(&tiling, 0).height, rect_of(&tiling, 1).height), (60, 60));
    // With 0 across the whole top, its piece is the whole line.
    let mut whole = columns(1);
    whole.insert_beside(1, 0, Edge::Bottom);
    whole.insert_beside(2, 1, Edge::Right);
    whole.drag(&whole.alone_at(&rows(&whole), ROOM, 250.0), ROOM, 40.0, 0.0);
    // The piece is the one under the pointer, not the first of the line:
    // on the right, 1 and 3 move, and 0 and 2 stay.
    tiling.drag(&tiling.alone_at(&rows(&tiling), ROOM, 250.0), ROOM, 30.0, 0.0);
    assert_eq!((rect_of(&tiling, 0).height, rect_of(&tiling, 1).height), (60, 30));
    assert_eq!((rect_of(&whole, 1).y, rect_of(&whole, 2).y), (40, 40));
}

#[test]
fn the_divider_at_a_side_of_a_pane_whole_or_its_piece() {
    let mut tiling = tiling_of(&[
        (0, [0.0, 0.0, 0.5, 0.5]),
        (1, [0.5, 0.0, 1.0, 0.5]),
        (2, [0.0, 0.5, 0.5, 1.0]),
        (3, [0.5, 0.5, 1.0, 1.0]),
    ]);
    let widths = |tiling: &Tiling<u32>| [0, 1, 2, 3].map(|leaf| rect_of(tiling, leaf).width);
    // At the border of the area, the one at the other side; alone, its piece.
    let (handle, at) = tiling.divider_beside(1, Edge::Right, true, ROOM).unwrap();
    assert_eq!(at, 150.0);
    tiling.drag(&handle, ROOM, at + 30.0, 0.0);
    assert_eq!(widths(&tiling), [180, 120, 150, 150]);
    // A step of 40 to the right from 150 would be 190: the line at 180, within
    // it, takes it, and from then on they are one.
    let (handle, at) = tiling.divider_beside(2, Edge::Right, true, ROOM).unwrap();
    tiling.drag(&handle, ROOM, at + 40.0, 40.0);
    assert_eq!(widths(&tiling), [180, 120, 180, 120]);
    let (handle, at) = tiling.divider_beside(2, Edge::Right, false, ROOM).unwrap();
    tiling.drag(&handle, ROOM, at + 30.0, 30.0);
    assert_eq!(widths(&tiling), [210, 90, 210, 90]);
    // None: one pane alone.
    assert_eq!(tiling_of(&[(0, [0.0, 0.0, 1.0, 1.0])]).divider_beside(0, Edge::Left, false, ROOM), None);
}
