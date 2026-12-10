use super::*;

#[test]
fn removing_gives_the_place_to_a_neighbour() {
    let mut tiling = columns(2);
    tiling.insert_beside(2, 1, Edge::Bottom);
    // Below it, 2 takes it, a single pane before two.
    assert!(tiling.remove(1));
    assert_eq!(rect_of(&tiling, 2), Rect { x: 150, y: 0, width: 150, height: 120 });
    assert!(tiling.remove(0));
    assert_eq!(rect_of(&tiling, 2), AREA);
    assert!(tiling.remove(2));
    assert!(tiling.is_empty());
    assert!(!tiling.remove(2));
}

#[test]
fn the_middle_of_a_pinwheel_can_go() {
    // P on top at the left, Q at the right, R at the bottom, S at the left,
    // and H in the middle: every neighbour of H goes past it.
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let tiles = [
        (0, bounds(0.0, 0.0, 0.75, 0.25)),
        (1, bounds(0.75, 0.0, 1.0, 0.75)),
        (2, bounds(0.25, 0.75, 1.0, 1.0)),
        (3, bounds(0.0, 0.25, 0.25, 1.0)),
        (4, bounds(0.25, 0.25, 0.75, 0.75)),
    ];
    let tiles = tiles.into_iter().map(|(leaf, bounds)| Tile { leaf: Some(leaf), bounds, pinned: None }).collect();
    let mut tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    // Each side could take it, shrinking another: it is left as a hole.
    assert!(tiling.remove(4));
    assert!(covers(&tiling));
    assert_eq!(tiling.holes(), [bounds(0.25, 0.25, 0.75, 0.75)]);
    // Given to its neighbours, they slide over it.
    let mut filled = Tiling::from_tiles(
        tiling.tiles().iter().copied().filter(|tile| tile.leaf.is_some()).collect(),
        &tiling.holes(),
    )
    .unwrap();
    assert!(covers(&filled) && filled.holes().is_empty());
    filled.remove(0);
}

#[test]
fn a_side_grows_over_a_hole_in_proportion() {
    // A B C D: D goes, and A, B and C share its place.
    let mut tiling = columns(4);
    assert!(tiling.remove(3));
    let widths: Vec<u32> = tiling.rects(ROOM).iter().map(|(_, rect)| rect.width).collect();
    assert_eq!(widths, [100, 100, 100]);
    // Pinned, B keeps its width and the others share it.
    tiling.set_pinned(1, Some((100, 120)));
    tiling.insert_beside(3, 2, Edge::Right);
    assert!(tiling.remove(3));
    assert_eq!(rect_of(&tiling, 1).width, 100);
    assert!(covers(&tiling));
}

#[test]
fn opposite_sides_share_a_hole() {
    // A B C over D over E: D goes, and A, B and C come down half of it, E up
    // the other half, as both are as deep.
    let row = Bounds { left: 0.0, top: 0.5, right: 1.0, bottom: 1.0 };
    let tiles = [(0, 0.0, 1.0 / 3.0), (1, 1.0 / 3.0, 2.0 / 3.0), (2, 2.0 / 3.0, 1.0)].map(|(leaf, left, right)| Tile {
        leaf: Some(leaf),
        bounds: Bounds { left, right, top: 0.0, bottom: 0.4 },
        pinned: None,
    });
    let mut tiles = tiles.to_vec();
    tiles.push(Tile { leaf: Some(3), bounds: Bounds { top: 0.4, bottom: 0.6, ..row }, pinned: None });
    tiles.push(Tile { leaf: Some(4), bounds: Bounds { top: 0.6, ..row }, pinned: None });
    let mut tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    assert!(tiling.remove(3));
    assert!(tiling.holes().is_empty() && covers(&tiling));
    assert_eq!((rect_of(&tiling, 1).height, rect_of(&tiling, 4).y), (60, 60));
    // Deeper on one side, that side takes more, in proportion.
    let mut deeper = tiling_of(&[(0, [0.0, 0.0, 1.0, 0.4]), (1, [0.0, 0.4, 1.0, 0.7]), (2, [0.0, 0.7, 1.0, 1.0])]);
    assert!(deeper.remove(1));
    assert_eq!(rect_of(&deeper, 0).height, 69);
    // Pinned, the top ones keep their size and the bottom one takes it all.
    let mut pinned = tiling.clone();
    pinned.insert_beside(5, 4, Edge::Top);
    pinned.set_pinned(1, Some((100, 60)));
    assert!(pinned.remove(5));
    assert_eq!((rect_of(&pinned, 1).height, rect_of(&pinned, 4).y), (60, 60));
}

#[test]
fn a_hole_stays_where_only_sides_at_a_corner_could_fill_it() {
    // Two by two: the top left one has a neighbour at its right and below.
    let mut tiling = columns(2);
    tiling.insert_beside(2, 0, Edge::Bottom);
    tiling.insert_beside(3, 1, Edge::Bottom);
    assert!(tiling.remove(0));
    let hole = Bounds { left: 0.0, top: 0.0, right: 0.5, bottom: 0.5 };
    assert_eq!((tiling.holes(), tiling.leaves()), (vec![hole], vec![1, 2, 3]));
    // A pane goes in it, or one moved there.
    assert!(tiling.move_to(3, Target::Hole(hole), Arrival::Swap));
    assert_eq!(tiling.bounds_of(3), Some(hole));
    assert!(covers(&tiling));
    // With no pane left, the holes go too.
    for leaf in tiling.leaves() {
        tiling.remove(leaf);
    }
    assert!(tiling.is_empty());
}

#[test]
fn a_hole_takes_a_pane_as_a_pane_does() {
    // Two by two without the top left one: 3, swapped with the hole, goes
    // there, and the hole where it was.
    let mut tiling = columns(2);
    tiling.insert_beside(2, 0, Edge::Bottom);
    tiling.insert_beside(3, 1, Edge::Bottom);
    tiling.remove(0);
    let hole = tiling.holes()[0];
    let moved_from = tiling.bounds_of(3).unwrap();
    assert!(tiling.move_to(3, Target::Hole(hole), Arrival::Swap));
    assert_eq!((tiling.bounds_of(3), tiling.holes()), (Some(hole), vec![moved_from]));
    // 2 on the left half of the hole: the hole keeps the other half.
    assert!(tiling.move_to(2, Target::Hole(moved_from), Arrival::Beside(Edge::Left)));
    assert_eq!(tiling.bounds_of(2).unwrap().right, tiling.holes()[0].left);
    assert!(covers(&tiling));
}

#[test]
fn a_side_that_meets_a_hole_can_take_it() {
    // Two by two without the top left one: from the right or from below.
    let mut tiling = columns(2);
    tiling.insert_beside(2, 0, Edge::Bottom);
    tiling.insert_beside(3, 1, Edge::Bottom);
    tiling.remove(0);
    let hole = tiling.holes()[0];
    let mut sides = tiling.hole_sides(hole);
    sides.sort_by_key(|edge| format!("{edge:?}"));
    assert_eq!(sides, [Edge::Bottom, Edge::Right]);
    assert!(!tiling.clone().fill_hole_from(hole, Edge::Top, ROOM));
    assert!(tiling.fill_hole_from(hole, Edge::Bottom, ROOM));
    assert!(tiling.holes().is_empty() && covers(&tiling));
    assert_eq!(rect_of(&tiling, 2), Rect { x: 0, y: 0, width: 150, height: 120 });
}

#[test]
fn a_pinned_side_can_take_a_hole_and_is_pinned_at_its_new_size() {
    // Two by two without the top left one, the top right one pinned: it can
    // still take the hole from the right, and is pinned as wide as all.
    let mut tiling = columns(2);
    tiling.insert_beside(2, 0, Edge::Bottom);
    tiling.insert_beside(3, 1, Edge::Bottom);
    tiling.remove(0);
    let hole = tiling.holes()[0];
    tiling.set_pinned(1, Some((150, 60)));
    let mut sides = tiling.hole_sides(hole);
    sides.sort_by_key(|edge| format!("{edge:?}"));
    assert_eq!(sides, [Edge::Bottom, Edge::Right]);
    assert!(tiling.fill_hole_from(hole, Edge::Right, ROOM));
    assert!(tiling.holes().is_empty() && covers(&tiling));
    assert_eq!(rect_of(&tiling, 1), Rect { x: 0, y: 0, width: 300, height: 60 });
    assert_eq!(tiling.pinned(1), Some((300, 60)));
}
