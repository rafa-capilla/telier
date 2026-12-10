use super::*;

/// Rafa's workspace: three columns, pinned panes in two of them and a hole
/// in the middle one.
fn three_columns_with_pins() -> Tiling<u32> {
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let tile = |leaf, bounds, pinned| Tile { leaf, bounds, pinned };
    let tiles = vec![
        tile(Some(1), bounds(0.644285, 0.0, 1.0, 0.531424), None),
        tile(Some(2), bounds(0.0, 0.0, 0.335731, 0.518519), None),
        tile(Some(3), bounds(0.335731, 0.0, 0.644285, 0.318519), Some((778, 430))),
        tile(Some(4), bounds(0.335731, 0.654815, 0.644285, 1.0), Some((772, 466))),
        tile(Some(5), bounds(0.0, 0.518519, 0.335731, 1.0), Some((840, 650))),
        tile(Some(6), bounds(0.644285, 0.531424, 0.822142, 1.0), None),
        tile(Some(7), bounds(0.822142, 0.531424, 1.0, 1.0), None),
        tile(None, bounds(0.335731, 0.318519, 0.644285, 0.654815), None),
    ];
    Tiling::from_tiles(tiles, &[]).unwrap()
}

const WINDOW: LayoutArea =
    LayoutArea { area: Rect { x: 0, y: 0, width: 2500, height: 1350 }, divider: 6, minimum: 80, snap: 0 };

#[test]
fn pins_in_other_columns_do_not_hold_a_divider() {
    // Pulling up the divider over 5, pinned, beside 3, pinned in the next
    // column: 5 grows and 2 shrinks, and nothing else moves.
    let mut tiling = three_columns_with_pins();
    let before = tiling.rects(WINDOW);
    let over_five = tiling
        .dividers(WINDOW)
        .into_iter()
        .find(|divider| divider.direction == Direction::Rows && divider.rect.x == 0)
        .unwrap();
    for position in [690.0, 650.0, 600.0, 640.0, 600.0] {
        tiling.drag(&over_five.handle, WINDOW, position, 0.0);
    }
    let after = tiling.rects(WINDOW);
    for ((leaf, was), (_, is)) in before.iter().zip(&after) {
        match leaf {
            2 => assert_eq!((is.y, is.height), (0, 597)),
            5 => assert_eq!((is.y, is.height), (603, 747)),
            _ => assert_eq!(was, is, "pane {leaf} moved"),
        }
    }
    assert_eq!(tiling.pinned(5), Some((840, 750)));
}

#[test]
fn a_window_resized_and_back_is_as_it_was() {
    let mut tiling = three_columns_with_pins();
    let before = tiling.rects(WINDOW);
    // Smaller: the pinned ones keep their pixels, the others give.
    let small = LayoutArea { area: Rect { width: 2000, height: 1100, ..WINDOW.area }, ..WINDOW };
    let shrunk = tiling.rects(small);
    let height_of = |rects: &[(u32, Rect)], leaf: u32| rects.iter().find(|(key, _)| *key == leaf).unwrap().1.height;
    assert_eq!(height_of(&shrunk, 3), height_of(&before, 3));
    assert_eq!(height_of(&shrunk, 5), height_of(&before, 5));
    assert!(height_of(&shrunk, 2) < height_of(&before, 2));
    // Even showing that, as a drag does, and back.
    tiling.rebase(small);
    assert_eq!(tiling.rects(small), shrunk);
    tiling.rebase(WINDOW);
    for ((leaf, was), (_, is)) in before.iter().zip(&tiling.rects(WINDOW)) {
        assert!(was.y.abs_diff(is.y) <= 1 && was.height.abs_diff(is.height) <= 1, "pane {leaf}: {was:?} {is:?}");
    }
}

#[test]
fn when_the_pinned_ones_do_not_fit_the_others_keep_the_minimum_and_they_give() {
    // Two columns, 0 over 1 and 2 over 3, with 0 and 3 pinned at 100 (not
    // at the same line, which could not keep both).
    let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
    let tiles = vec![
        Tile { leaf: Some(0), bounds: bounds(0.0, 0.0, 0.5, 0.5), pinned: Some((150, 100)) },
        Tile { leaf: Some(1), bounds: bounds(0.0, 0.5, 0.5, 1.0), pinned: None },
        Tile { leaf: Some(2), bounds: bounds(0.5, 0.0, 1.0, 0.4), pinned: None },
        Tile { leaf: Some(3), bounds: bounds(0.5, 0.4, 1.0, 1.0), pinned: Some((150, 100)) },
    ];
    let tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    // In 120 rows each column has room for its pin and 20 more.
    let height_of =
        |room: LayoutArea, leaf: u32| tiling.rects(room).into_iter().find(|(key, _)| *key == leaf).unwrap().1.height;
    let roomy = room(AREA, 0, 10);
    assert_eq!((height_of(roomy, 0), height_of(roomy, 1)), (100, 20));
    assert_eq!((height_of(roomy, 2), height_of(roomy, 3)), (20, 100));
    // With a minimum of 30, each pin gives 10.
    let tight = room(AREA, 0, 30);
    assert_eq!((height_of(tight, 0), height_of(tight, 1)), (90, 30));
    assert_eq!((height_of(tight, 2), height_of(tight, 3)), (30, 90));
}

#[test]
fn in_a_small_window_every_pane_keeps_the_minimum() {
    // Rafa's workspace in a window where the pinned ones do not fit either
    // way: all keep at least 40 pixels between their sides, and the two
    // pinned ones in the middle column give alike.
    let tiling = three_columns_with_pins();
    let small = LayoutArea { area: Rect { x: 0, y: 0, width: 1040, height: 640 }, divider: 0, minimum: 40, snap: 0 };
    let rects = tiling.rects(small);
    for (leaf, rect) in &rects {
        assert!(rect.width >= 40 && rect.height >= 40, "pane {leaf}: {rect:?}");
    }
    let hole = tiling.hole_rects(small)[0].1;
    assert!(hole.height >= 40);
    let height_of = |leaf: u32| rects.iter().find(|(key, _)| *key == leaf).unwrap().1.height as f64;
    let (top, bottom) = (height_of(3) / 430.0, height_of(4) / 466.0);
    assert!((top - bottom).abs() < 0.01, "{top} {bottom}");
}
