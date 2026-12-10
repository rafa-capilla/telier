use super::*;

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect { x, y, width, height }
}

fn side_chrome() -> WindowChrome {
    let mut chrome = WindowChrome::new(false, Vec::new());
    chrome.parts.side_bar = Some((rect(0, 0, 200, 300), rect(200, 0, 6, 300)));
    let (places, folders, add_project) = window_layout::side_folders(rect(0, 0, 200, 300), &[2, 1], 30, 3);
    (chrome.tabs, chrome.side_folders) = (places, folders);
    chrome.pluses = vec![(TabLevel::Project, add_project)];
    chrome
}

#[test]
fn at_the_side_a_project_is_dragged_over_its_rows_and_its_workspaces() {
    let chrome = side_chrome();
    let projects = chrome.tab_slots(TabLevel::Project);
    assert_eq!(projects, [(0, rect(0, 0, 200, 90)), (1, rect(0, 132, 200, 60))]);
    let workspaces = chrome.tab_slots(TabLevel::Workspace(0));
    assert_eq!(workspaces, [(0, rect(0, 30, 200, 30)), (1, rect(0, 60, 200, 30))]);
}

#[test]
fn new_panes_from_their_section_or_the_list_of_an_empty_workspace() {
    let mut chrome = WindowChrome::new(false, vec!["terminal".into(), "text".into()]);
    chrome.size = (400, 300);
    chrome.lay_out(&Workbench::new(), &crate::window_state::DEFAULT);
    // With no tab, there is nowhere to open them.
    assert_eq!((chrome.parts.kinds_bar, chrome.new_pane_list.as_ref()), (None, None));
    chrome.kind_buttons = vec![rect(0, 30, 130, 30)];
    let (list, mut rows) = window_layout::centred_list_layout(rect(130, 30, 270, 270), 3, 28, 260);
    chrome.new_pane_list = Some(NewPaneList { rect: list, heading: rows.remove(0), rows });
    assert_eq!(chrome.hit(5.0, 35.0), Some(ChromeHit::NewPane(0)));
    let rows = &chrome.new_pane_list.as_ref().unwrap().rows;
    let (second, heading) = (rows[1], chrome.new_pane_list.as_ref().unwrap().heading);
    assert_eq!(chrome.hit(second.x as f64 + 1.0, second.y as f64 + 1.0), Some(ChromeHit::NewPane(1)));
    assert_eq!(chrome.hit(heading.x as f64 + 1.0, heading.y as f64 + 1.0), None);
}

#[test]
fn a_tab_is_hit_on_its_close_button_or_elsewhere() {
    let chrome = side_chrome();
    let close = window_layout::close_button(rect(0, 30, 200, 30), 30);
    let (x, y) = (close.x as f64 + 1.0, close.y as f64 + 1.0);
    assert_eq!(chrome.hit(x, y), Some(ChromeHit::Close(TabLevel::Workspace(0), 0)));
    assert_eq!(chrome.hit(5.0, 35.0), Some(ChromeHit::Tab(TabLevel::Workspace(0), 0)));
    assert_eq!(chrome.hit(5.0, 5.0), Some(ChromeHit::Tab(TabLevel::Project, 0)));
}

#[test]
fn a_hole_is_pressed_on_its_plus_and_a_divider_beside_it_on_the_divider() {
    use workbench::tiling::{Bounds, Tile, Tiling};
    // A hole on the left half, a pane on the right one.
    let (left, right) = (Bounds { right: 0.5, ..Bounds::WHOLE }, Bounds { left: 0.5, ..Bounds::WHOLE });
    let tiles =
        vec![Tile { leaf: Some(0_u32), bounds: right, pinned: None }, Tile { leaf: None, bounds: left, pinned: None }];
    let tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    let area = rect(0, 0, 200, 100);
    let mut chrome = WindowChrome::new(false, Vec::new());
    chrome.dividers = tiling.dividers(LayoutArea { area, divider: 6, minimum: 0, snap: 0 });
    chrome.holes = tiling.hole_rects(LayoutArea { area, divider: 6, minimum: 0, snap: 0 });
    let hole = chrome.holes[0].1;
    // Only its `+`, in the middle, opens the kinds.
    assert_eq!(chrome.hit(50.0, 50.0), Some(ChromeHit::Hole(0)));
    assert_eq!(chrome.hit(10.0, 10.0), None);
    let at_the_edge = (hole.x + hole.width) as f64 - 1.0;
    assert!(chrome.divider_at(at_the_edge, 50.0).is_some());
    assert_eq!(chrome.hit(at_the_edge, 50.0), None);
}

#[test]
fn on_top_the_workspaces_tabs_start_where_the_projects_do() {
    let mut chrome = WindowChrome::new(false, vec!["terminal".into()]);
    let bars = Bars::Across { at_the_bottom: false, with_workspaces: true };
    let thickness = chrome.kind_tile().0;
    for kinds in [None, Some((BarPlace::Left, thickness)), Some((BarPlace::Right, thickness))] {
        chrome.parts =
            window_layout::window_parts((800, 600), chrome.cell(), chrome.padding(), bars, kinds, CORNER.len() as u32);
        chrome.lay_out_tabs(&Workbench::new());
        let start_of = |level| chrome.plus_of(level).map(|plus| plus.x);
        assert_eq!(start_of(TabLevel::Workspace(0)), start_of(TabLevel::Project), "{kinds:?}");
    }
}

#[test]
fn the_buttons_of_the_corner_are_hit_and_the_icon_is_not() {
    let mut chrome = WindowChrome::new(false, Vec::new());
    chrome.size = (400, 300);
    chrome.lay_out(&Workbench::new(), &crate::window_state::DEFAULT);
    let at = |cell: CornerCell| {
        let (_, rect) = chrome.corner.iter().find(|(each, _)| *each == cell).copied().unwrap();
        chrome.hit(rect.x as f64 + 1.0, rect.y as f64 + 1.0)
    };
    assert_eq!(at(CornerCell::AppIcon), None);
    for button in [CornerButton::ProgramMenu, CornerButton::Theme, CornerButton::Settings] {
        assert_eq!(at(CornerCell::Button(button)), Some(ChromeHit::CornerButton(button)));
    }
}

#[test]
fn the_keys_go_to_what_faces_them_first_then_the_nearest() {
    use super::navigating::nearest_towards;
    let from = rect(100, 100, 50, 50);
    let candidates = [("above, facing", rect(120, 0, 20, 20), false), ("above, nearer", rect(300, 60, 20, 20), false)];
    assert_eq!(nearest_towards(from, Edge::Top, candidates.into_iter()), Some("above, facing"));
    let candidates = [("far", rect(160, 0, 20, 20), false), ("near", rect(160, 110, 20, 20), false)];
    assert_eq!(nearest_towards(from, Edge::Right, candidates.into_iter()), Some("near"));
    assert_eq!(nearest_towards(from, Edge::Bottom, candidates.into_iter()), None);
    // A pane counts only facing.
    let candidates = [("pane", rect(300, 300, 20, 20), true)];
    assert_eq!(nearest_towards(from, Edge::Right, candidates.into_iter()), None);
}
