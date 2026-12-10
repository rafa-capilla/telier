use super::*;

#[test]
fn a_frame_reaches_along_its_row() {
    // A B C over A D F: on top of B, the row is A, B and C.
    let mut tiling = columns(3);
    tiling.insert_beside(3, 1, Edge::Bottom);
    tiling.insert_beside(4, 2, Edge::Bottom);
    let row = tiling.frame_row(Target::Pane(1), Edge::Top, ROOM).unwrap();
    assert_eq!(row.parts.iter().map(|part| part.leaf).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(2)]);
    assert_eq!(row.own, 1);
    // Under B, D is on the same line: B and C.
    let row = tiling.frame_row(Target::Pane(1), Edge::Bottom, ROOM).unwrap();
    assert_eq!(row.parts.iter().map(|part| part.leaf).collect::<Vec<_>>(), vec![Some(1), Some(2)]);
}

#[test]
fn a_frame_squeezes_what_is_under_it_in_proportion() {
    // A, B over D, C and G in columns: G on top of B alone. B and D give it
    // room in proportion, and it ends as tall as B.
    let mut tiling = tiling_of(&[
        (0, [0.0, 0.0, 0.25, 1.0]),
        (1, [0.25, 0.0, 0.5, 0.5]),
        (3, [0.25, 0.5, 0.5, 1.0]),
        (2, [0.5, 0.0, 0.75, 1.0]),
        (4, [0.75, 0.0, 1.0, 1.0]),
    ]);
    assert!(tiling.move_to(
        4,
        Target::Pane(1),
        Arrival::Framed(Frame { edge: Edge::Top, first: Target::Pane(1), last: Target::Pane(1), joins: false })
    ));
    assert!(covers(&tiling));
    let (framed, below, under) = (rect_of(&tiling, 4), rect_of(&tiling, 1), rect_of(&tiling, 3));
    // G's place went to all three columns at its left.
    assert_eq!((framed.x, framed.width, framed.y), (100, 100, 0));
    assert_eq!((framed.height, below.height, under.height), (40, 40, 40));
    assert_eq!(rect_of(&tiling, 0), Rect { x: 0, y: 0, width: 100, height: 120 });
}

#[test]
fn a_frame_over_part_of_a_row_that_no_cut_splits() {
    // A B C over A D D (D under B and C): F on top of A and B. No cut from
    // edge to edge splits the result; C and D stay as they were.
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let third = 1.0 / 3.0;
    let tiles = [
        (0, bounds(0.0, 0.0, third, 1.0)),
        (1, bounds(third, 0.0, 2.0 * third, 0.5)),
        (2, bounds(2.0 * third, 0.0, 1.0, 0.5)),
        (3, bounds(third, 0.5, 1.0, 1.0)),
    ];
    let tiles = tiles.into_iter().map(|(leaf, bounds)| Tile { leaf: Some(leaf), bounds, pinned: None }).collect();
    let mut tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    let (third_before, under_before) = (rect_of(&tiling, 2), rect_of(&tiling, 3));
    assert!(tiling.insert_at(
        5,
        Target::Pane(1),
        Arrival::Framed(Frame { edge: Edge::Top, first: Target::Pane(0), last: Target::Pane(1), joins: false })
    ));
    assert!(covers(&tiling));
    assert_eq!((rect_of(&tiling, 2), rect_of(&tiling, 3)), (third_before, under_before));
    let framed = rect_of(&tiling, 5);
    assert_eq!((framed.x, framed.y, framed.width), (0, 0, 200));
    assert_eq!(rect_of(&tiling, 0).y, framed.height);
}

#[test]
fn a_pane_framed_where_it_is_stays_and_goes_back_alike() {
    // A B C D: B on the frame at the left of C is where it is.
    let mut tiling = columns(4);
    let before = tiling.clone();
    let frame = Frame { edge: Edge::Left, first: Target::Pane(2), last: Target::Pane(2), joins: false };
    assert!(tiling.move_to(1, Target::Pane(2), Arrival::Framed(frame)));
    assert_eq!(tiling, before);
    // On the frame at the right of A, also where it is; and taken out, A,
    // C and D share its place alike.
    assert!(tiling.move_to(
        1,
        Target::Pane(0),
        Arrival::Framed(Frame { edge: Edge::Right, first: Target::Pane(0), last: Target::Pane(0), joins: false })
    ));
    assert_eq!(tiling, before);
    tiling.remove(1);
    let widths: Vec<u32> = tiling.rects(ROOM).iter().map(|(_, rect)| rect.width).collect();
    assert_eq!(widths, [100, 100, 100]);
}

#[test]
fn a_frame_splits_a_row_and_its_half_disc_goes_under_it() {
    // A B C D over E: D on the frame under A, over A to C, splits them; E
    // stays. With the half-disc, it goes between them and E, which gives
    // room too.
    let tiles = [
        (0, [0.0, 0.0, 0.25, 0.5]),
        (1, [0.25, 0.0, 0.5, 0.5]),
        (2, [0.5, 0.0, 0.75, 0.5]),
        (3, [0.75, 0.0, 1.0, 0.5]),
        (4, [0.0, 0.5, 1.0, 1.0]),
    ];
    let frame = Frame { edge: Edge::Bottom, first: Target::Pane(0), last: Target::Pane(2), joins: false };
    let mut split = tiling_of(&tiles);
    assert!(split.move_to(3, Target::Pane(0), Arrival::Framed(frame)));
    assert_eq!((rect_of(&split, 4).y, rect_of(&split, 3).width), (60, 300));
    assert!(rect_of(&split, 0).height < 60);
    let mut under = tiling_of(&tiles);
    assert!(under.move_to(3, Target::Pane(0), Arrival::Framed(Frame { joins: true, ..frame })));
    assert!(rect_of(&under, 4).y > 60 && rect_of(&under, 4).height < 60);
    assert!(covers(&split) && covers(&under));
}

#[test]
fn a_frame_on_an_inner_edge_moves_both_sides_apart() {
    // A B C over E: D on the right of A goes between A and B, and the four
    // end as wide.
    let mut tiling = tiling_of(&[
        (0, [0.0, 0.0, 1.0 / 3.0, 0.5]),
        (1, [1.0 / 3.0, 0.0, 2.0 / 3.0, 0.5]),
        (2, [2.0 / 3.0, 0.0, 1.0, 0.5]),
        (4, [0.0, 0.5, 1.0, 1.0]),
    ]);
    assert!(tiling.insert_at(
        3,
        Target::Pane(0),
        Arrival::Framed(Frame { edge: Edge::Right, first: Target::Pane(0), last: Target::Pane(0), joins: false })
    ));
    assert!(covers(&tiling));
    let widths: Vec<u32> = [0, 3, 1, 2].iter().map(|&leaf| rect_of(&tiling, leaf).width).collect();
    assert_eq!(widths, [75, 75, 75, 75]);
    assert_eq!(rect_of(&tiling, 3).height, 60);
    // Under B, where the pane below goes past it, only B gives room.
    assert!(tiling.insert_at(
        5,
        Target::Pane(1),
        Arrival::Framed(Frame { edge: Edge::Bottom, first: Target::Pane(1), last: Target::Pane(1), joins: false })
    ));
    assert!(covers(&tiling));
    assert_eq!((rect_of(&tiling, 5).x, rect_of(&tiling, 4).y), (rect_of(&tiling, 1).x, 60));
}
