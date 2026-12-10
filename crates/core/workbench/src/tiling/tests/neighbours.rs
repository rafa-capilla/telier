use super::*;
use crate::dialog::Dialog;
use crate::floating::FloatMode;
use crate::open::{OpenWorkspace, Workbench, WorkspaceGroup};
use std::collections::BTreeMap;

/// A window of a usual size, with its dividers and minimum.
const WINDOW: LayoutArea =
    LayoutArea { area: Rect { x: 50, y: 60, width: 1100, height: 700 }, divider: 6, minimum: 40, snap: 8 };

const KEYS: [(char, Edge); 4] = [('w', Edge::Top), ('a', Edge::Left), ('s', Edge::Bottom), ('d', Edge::Right)];

fn edge_of(key: char) -> Edge {
    KEYS.into_iter().find(|(letter, _)| *letter == key).unwrap().1
}

/// Tiles from their letters and sides.
fn lettered(tiles: &[(char, [f64; 4])]) -> Tiling<u32> {
    let tiles: Vec<(u32, [f64; 4])> = tiles.iter().map(|&(letter, sides)| (letter as u32, sides)).collect();
    tiling_of(&tiles)
}

/// Where `key` takes from `leaf`: it stays with no pane there.
fn moved(tiling: &Tiling<u32>, room: LayoutArea, leaf: u32, key: char) -> u32 {
    pane_towards(tiling, room, leaf, edge_of(key)).unwrap_or(leaf)
}

/// The pane `edge` takes to from `leaf`, if a pane is there.
fn pane_towards(tiling: &Tiling<u32>, room: LayoutArea, leaf: u32, edge: Edge) -> Option<u32> {
    match tiling.neighbour(Target::Pane(leaf), edge, room)? {
        Target::Pane(found) => Some(found),
        Target::Hole(_) => None,
    }
}

/// Follows `route` from `start`: each step a key and the pane where it has
/// to end, the same one if there is none there.
fn follow(name: &str, tiling: &Tiling<u32>, start: char, route: &str) {
    let mut at = start;
    for (index, step) in route.split_whitespace().enumerate() {
        let (key, expected) = (step.chars().next().unwrap(), step.chars().nth(1).unwrap());
        let found = char::from_u32(moved(tiling, WINDOW, at as u32, key)).unwrap();
        assert_eq!(found, expected, "{name}: step {} ({key} from {at})", index + 1);
        at = found;
    }
}

/// Turned over its diagonal: left is top, and right is bottom.
fn turned<const COUNT: usize>(tiles: [(char, [f64; 4]); COUNT]) -> [(char, [f64; 4]); COUNT] {
    tiles.map(|(letter, [left, top, right, bottom])| (letter, [top, left, bottom, right]))
}

/// The pinwheel: C in the middle, and round it A, B, E and D.
const PINWHEEL: [(char, [f64; 4]); 5] = [
    ('A', [0.0, 0.0, 0.6, 0.35]),
    ('B', [0.6, 0.0, 1.0, 0.65]),
    ('C', [0.4, 0.35, 0.6, 0.65]),
    ('D', [0.0, 0.35, 0.4, 1.0]),
    ('E', [0.4, 0.65, 1.0, 1.0]),
];

/// Two at the left, A over B, and C at the right.
const TIE: [(char, [f64; 4]); 3] =
    [('A', [0.0, 0.0, 0.5, 0.5]), ('B', [0.0, 0.5, 0.5, 1.0]), ('C', [0.5, 0.0, 1.0, 1.0])];

/// Two at the left, A over B; three at the right, C, D and E, and D in
/// front of a little of both.
const CORNERS: [(char, [f64; 4]); 5] = [
    ('A', [0.0, 0.0, 0.5, 0.5]),
    ('B', [0.0, 0.5, 0.5, 1.0]),
    ('C', [0.5, 0.0, 1.0, 0.35]),
    ('D', [0.5, 0.35, 1.0, 0.65]),
    ('E', [0.5, 0.65, 1.0, 1.0]),
];

/// A workspace in use: A, B and C down the left; H over I and J, K, L and
/// M, and N, in the middle; then D over F, and E down the right.
const IN_USE: [(char, [f64; 4]); 13] = [
    ('A', [0.0, 0.0, 0.177545, 0.5]),
    ('B', [0.0, 0.5, 0.177545, 0.75]),
    ('C', [0.0, 0.75, 0.177545, 1.0]),
    ('D', [0.728135, 0.0, 0.851587, 0.5]),
    ('E', [0.851587, 0.0, 1.0, 1.0]),
    ('F', [0.728135, 0.5, 0.851587, 1.0]),
    ('H', [0.177545, 0.0, 0.728135, 0.485816]),
    ('I', [0.177545, 0.485816, 0.351582, 0.562697]),
    ('J', [0.351582, 0.485816, 0.513742, 0.562697]),
    ('K', [0.177545, 0.562697, 0.383052, 0.79217]),
    ('L', [0.383052, 0.562697, 0.513742, 0.79217]),
    ('M', [0.513742, 0.485816, 0.728135, 0.79217]),
    ('N', [0.177545, 0.79217, 0.728135, 1.0]),
];

#[test]
fn round_a_pinwheel() {
    let tiling = lettered(&PINWHEEL);
    follow("pinwheel", &tiling, 'A', "sC dB aC wA sC aD dC sE wC wA wA aA dB wB sE dE aD wA sC");
    // Turned, it goes round the other way: A down the left, and D on top.
    follow("turned pinwheel", &lettered(&turned(PINWHEEL)), 'A', "dC sB wC aA dC wD sC dE aC aA aA wA");
}

#[test]
fn as_near_in_all_the_topmost_or_the_one_at_the_right() {
    follow("tie", &lettered(&TIE), 'A', "wA aA sB dC aA dC sC wC dC aA sB sB wA");
    follow("turned tie", &lettered(&turned(TIE)), 'A', "dB sC wB aA sC dC aC wB");
}

#[test]
fn from_a_corner_the_one_beside_and_not_one_that_touches_it_a_little() {
    follow("corners", &lettered(&CORNERS), 'A', "dC sD sE aB wA dC aA sB dE wD wC sD dD aA");
    follow("turned corners", &lettered(&turned(CORNERS)), 'A', "sC dD dE wB aA sC wA dB sE aD");
}

#[test]
fn of_two_that_reach_the_middle_of_the_area_the_one_with_its_middle_nearer() {
    // B is nearer to the middle of the area, and A is in front of D.
    let tiles = [
        ('A', [0.0, 0.0, 0.5, 0.5]),
        ('B', [0.5, 0.0, 0.6, 0.5]),
        ('C', [0.6, 0.0, 1.0, 0.5]),
        ('D', [0.0, 0.5, 0.9, 1.0]),
        ('E', [0.9, 0.5, 1.0, 1.0]),
    ];
    follow("middles", &lettered(&tiles), 'D', "wB sD wB");
}

/// Numbers from 0 to `count`, not included.
fn below(seed: &mut u64, count: usize) -> usize {
    next(seed) as usize % count
}

/// A window from small to large.
fn any_window(seed: &mut u64) -> LayoutArea {
    let area = Rect { width: 700 + below(seed, 1900) as u32, height: 500 + below(seed, 1000) as u32, ..WINDOW.area };
    LayoutArea { area, ..WINDOW }
}

/// Changes a tiling some times by what the mouse does: dragging a divider,
/// or moving or swapping panes; none that leaves a hole.
fn shuffle(tiling: &mut Tiling<u32>, seed: &mut u64, times: usize, room: LayoutArea) {
    for _ in 0..times {
        let leaves = tiling.leaves();
        let (leaf, target) = (leaves[below(seed, leaves.len())], leaves[below(seed, leaves.len())]);
        let edge = Edge::ALL[below(seed, 4)];
        let mut changed = tiling.clone();
        match below(seed, 3) {
            0 => {
                let dividers = changed.dividers(room);
                if !dividers.is_empty() {
                    let divider = &dividers[below(seed, dividers.len())];
                    changed.drag(&divider.handle, room, below(seed, 2600) as f64, 0.0);
                }
            }
            1 => {
                changed.swap(leaf, target);
            }
            _ if leaf != target => {
                changed.move_to(leaf, Target::Pane(target), Arrival::Beside(edge));
            }
            _ => {}
        }
        if changed.holes().is_empty() {
            *tiling = changed;
        }
    }
}

/// The panes that touch `leaf` on `edge`, each with the part of the shorter
/// of the two sides that they share, and how far it is, along the edge,
/// from the middle of the area.
fn beside(
    tiling: &Tiling<u32>,
    rects: &BTreeMap<u32, Rect>,
    area: Rect,
    leaf: u32,
    edge: Edge,
) -> BTreeMap<u32, (f64, f64)> {
    let from = tiling.bounds_of(leaf).unwrap();
    let side = across(edge.direction());
    let span = |rect: Rect| match side {
        Direction::Columns => (rect.x as f64, rect.right() as f64),
        Direction::Rows => (rect.y as f64, rect.bottom() as f64),
    };
    let (start, end) = span(rects[&leaf]);
    let (area_start, area_end) = span(area);
    let middle = (area_start + area_end) / 2.0;
    let touching = tiling.tiles().iter().filter(|tile| {
        let ((first, last), (other_first, other_last)) = (from.along(side), tile.bounds.along(side));
        let shared = last.min(other_last) - first.max(other_first);
        (tile.bounds.side(edge.opposite()) - from.side(edge)).abs() < 1e-9 && shared > 1e-9
    });
    touching
        .filter_map(|tile| {
            let (other_start, other_end) = span(rects[&tile.leaf?]);
            let shorter = (end - start).min(other_end - other_start);
            let shared = (end.min(other_end) - start.max(other_start)) / shorter;
            Some((tile.leaf?, (shared, (other_start - middle).max(middle - other_end).max(0.0))))
        })
        .collect()
}

/// Where each key takes from each pane.
type Moves = BTreeMap<(u32, char), u32>;

/// Every move, after looking that it ends where the rule says, told apart
/// from how it is done: at a pane that touches on that side, not one that
/// shares little if another shares much, and, of those that share much,
/// none nearer to the middle. With room for what is as near.
fn checked_moves(tiling: &Tiling<u32>, room: LayoutArea) -> Moves {
    let rects: BTreeMap<u32, Rect> = tiling.rects(room).into_iter().collect();
    let mut moves = Moves::new();
    for leaf in tiling.leaves() {
        for (key, edge) in KEYS {
            let beside = beside(tiling, &rects, room.area, leaf, edge);
            let found = pane_towards(tiling, room, leaf, edge);
            moves.insert((leaf, key), found.unwrap_or(leaf));
            let context = || format!("{key} from {leaf} to {found:?} in {:?} of {:?}", room.area, tiling.tiles());
            let Some(found) = found else {
                assert!(beside.is_empty(), "there is a pane: {}", context());
                continue;
            };
            let &(shared, away) = beside.get(&found).unwrap_or_else(|| panic!("they do not touch: {}", context()));
            let facing = beside.values().filter(|(shared, _)| *shared > 0.8);
            let nearest = facing.map(|(_, away)| *away).fold(f64::INFINITY, f64::min);
            if nearest.is_finite() {
                assert!(shared > 0.49, "they share little: {}", context());
                let as_near = 2.0 * (room.divider as f64 + 2.0);
                assert!(away <= nearest + as_near, "another is nearer to the middle: {}", context());
            }
        }
    }
    moves
}

/// That every pane is reached from every other.
fn check_all_are_reached(leaves: &[u32], moves: &Moves, tiling: &Tiling<u32>) {
    for &start in leaves {
        let mut reached = vec![start];
        let mut next = 0;
        while let Some(&leaf) = reached.get(next) {
            next += 1;
            for (key, _) in KEYS {
                let found = moves[&(leaf, key)];
                if !reached.contains(&found) {
                    reached.push(found);
                }
            }
        }
        assert_eq!(reached.len(), leaves.len(), "from {start} only {reached:?} of {:?}", tiling.tiles());
    }
}

/// Back and forth, again and again, ends between the same two panes, or at
/// one.
fn check_back_and_forth(leaves: &[u32], moves: &Moves, tiling: &Tiling<u32>) {
    for (key, back) in [('w', 's'), ('a', 'd')] {
        let round = |leaf: u32| moves[&(moves[&(leaf, key)], back)];
        for &start in leaves {
            let settled = leaves.iter().fold(start, |leaf, _| round(leaf));
            assert_eq!(round(settled), settled, "{key}{back} from {start} of {:?}", tiling.tiles());
        }
    }
}

/// Where each key takes from each pane of [`IN_USE`], told by the rule and
/// not by the code: the pane, and up, left, down and right.
const IN_USE_MOVES: [&str; 13] = [
    "A AABH", "B ABCI", "C BCCN", "D DHFE", "E EDEE", "F DMFE", "H HAJD", "I HBKJ", "J HILM", "K IBNL", "L JKNM",
    "M HJNF", "N LCNF",
];

#[test]
fn a_workspace_in_use_from_every_pane() {
    let tiling = lettered(&IN_USE);
    for moves in IN_USE_MOVES {
        let start = moves.chars().next().unwrap();
        for ((key, _), expected) in KEYS.into_iter().zip(moves.chars().skip(2)) {
            follow("in use", &tiling, start, &format!("{key}{expected}"));
        }
    }
}

#[test]
fn the_focus_follows_a_long_random_walk() {
    let expected: BTreeMap<(u32, char), u32> = IN_USE_MOVES
        .iter()
        .flat_map(|moves| {
            let start = moves.chars().next().unwrap() as u32;
            KEYS.into_iter().zip(moves.chars().skip(2)).map(move |((key, _), end)| ((start, key), end as u32))
        })
        .collect();
    let workspace = OpenWorkspace::new("1", lettered(&IN_USE));
    let mut workbench = Workbench {
        groups: vec![WorkspaceGroup { project: None, workspaces: vec![workspace], front: 0 }],
        ..Workbench::new()
    };
    let mut at = workbench.focused().unwrap();
    let mut seed = 5;
    for step in 0..20_000 {
        let (key, edge) = KEYS[below(&mut seed, 4)];
        let found = workbench.focus_towards(None, edge, WINDOW);
        let end = expected[&(at, key)];
        let went = found.map(|_| workbench.focused().unwrap());
        assert_eq!(
            (workbench.focused(), went),
            (Some(end), (end != at).then_some(end)),
            "step {step}: {key} from {at}"
        );
        at = end;
    }
}

#[test]
fn only_the_tiling_is_moved_in_and_not_under_a_modal_pane() {
    let mut workspace = OpenWorkspace::new("1", lettered(&TIE));
    workspace.push_floating(1, FloatMode::Modeless);
    workspace.focus = Some(1);
    let mut workbench = Workbench {
        groups: vec![WorkspaceGroup { project: None, workspaces: vec![workspace], front: 0 }],
        ..Workbench::new()
    };
    let [upper, lower] = ['A' as u32, 'B' as u32];
    // From a floating pane, not until the focus goes to the tiling.
    assert!(workbench.focus_towards(None, Edge::Bottom, WINDOW).is_none());
    assert!(workbench.focus_tiling());
    assert_eq!(workbench.focused(), Some(upper));
    assert_eq!(workbench.focus_towards(None, Edge::Bottom, WINDOW), Some(Target::Pane(lower)));
    assert_eq!(workbench.focused(), Some(lower));
    workbench.workshop = Some(2);
    assert!(workbench.focus_towards(None, Edge::Top, WINDOW).is_none() && !workbench.focus_tiling());
    workbench.workshop = None;
    workbench.dialog = Some(Dialog { key: 3, frame: Dialog::FRAME });
    assert!(workbench.focus_towards(None, Edge::Top, WINDOW).is_none() && !workbench.focus_tiling());
    workbench.dialog = None;
    workbench.front_workspace_mut().unwrap().push_floating(4, FloatMode::Modal);
    assert!(workbench.focus_towards(None, Edge::Top, WINDOW).is_none() && !workbench.focus_tiling());
    assert_eq!(workbench.focused(), Some(lower));
}

/// Copies of `tiles` changed at random, in windows of any size: every step
/// from every pane, that all are reached, and back and forth.
fn check_copies(tiles: &[(char, [f64; 4])], copies: usize, seed: &mut u64) {
    for _ in 0..copies {
        let mut tiling = lettered(tiles);
        let room = any_window(seed);
        let times = below(seed, 30);
        shuffle(&mut tiling, seed, times, room);
        let (leaves, moves) = (tiling.leaves(), checked_moves(&tiling, room));
        check_all_are_reached(&leaves, &moves, &tiling);
        check_back_and_forth(&leaves, &moves, &tiling);
    }
}

#[test]
fn any_change_of_the_three_cases_keeps_the_rule() {
    let mut seed = 3;
    for tiles in [&PINWHEEL[..], &TIE[..], &CORNERS[..]] {
        check_copies(tiles, 200, &mut seed);
    }
}

#[test]
fn any_change_of_a_workspace_in_use_keeps_the_rule() {
    check_copies(&IN_USE, 1500, &mut 11);
}

#[test]
fn the_keys_go_to_holes_and_from_them() {
    // Two by two, with the top left one gone.
    let mut tiling = columns(2);
    tiling.insert_beside(2, 0, Edge::Bottom);
    tiling.insert_beside(3, 1, Edge::Bottom);
    assert!(tiling.remove(0));
    let hole = Target::Hole(Bounds { left: 0.0, top: 0.0, right: 0.5, bottom: 0.5 });
    assert_eq!(tiling.neighbour(Target::Pane(1), Edge::Left, WINDOW), Some(hole));
    assert_eq!(tiling.neighbour(Target::Pane(2), Edge::Top, WINDOW), Some(hole));
    assert_eq!(tiling.neighbour(hole, Edge::Right, WINDOW), Some(Target::Pane(1)));
    assert_eq!(tiling.neighbour(hole, Edge::Bottom, WINDOW), Some(Target::Pane(2)));
    assert_eq!(tiling.neighbour(hole, Edge::Left, WINDOW), None);
}
