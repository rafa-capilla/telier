use super::*;

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect { x, y, width, height }
}

#[test]
fn borders_of_the_window() {
    let at = |x, y| border_at((100, 50), x, y, 4.0, 10.0);
    assert_eq!(at(50.0, 25.0), None);
    assert_eq!(at(50.0, 1.0), Some(WindowBorder::North));
    assert_eq!(at(50.0, 48.0), Some(WindowBorder::South));
    assert_eq!(at(1.0, 25.0), Some(WindowBorder::West));
    assert_eq!(at(99.0, 25.0), Some(WindowBorder::East));
    // Near a corner along either side.
    assert_eq!(at(8.0, 1.0), Some(WindowBorder::NorthWest));
    assert_eq!(at(99.0, 45.0), Some(WindowBorder::SouthEast));
    assert_eq!(at(1.0, 45.0), Some(WindowBorder::SouthWest));
    assert_eq!(at(95.0, 2.0), Some(WindowBorder::NorthEast));
    assert_eq!(at(150.0, 25.0), None);
}

#[test]
fn parts_with_the_tabs_on_top() {
    let across = |with_workspaces| Bars::Across { at_the_bottom: false, with_workspaces };
    let parts = window_parts((100, 80), 10, 0, across(true), None, 4);
    assert_eq!(
        (parts.top_bar, parts.project_bar, parts.workspace_bar, parts.side_bar),
        (rect(0, 0, 100, 10), Some(rect(0, 0, 100, 10)), Some(rect(0, 10, 100, 10)), None)
    );
    assert_eq!(parts.pane_area, rect(0, 20, 100, 60));
    assert_eq!(window_parts((100, 80), 10, 0, across(false), None, 4).pane_area, rect(0, 10, 100, 70));
    // A window smaller than its bars leaves no room for the panes.
    assert_eq!(window_parts((100, 15), 10, 0, across(true), None, 4).pane_area.height, 0);
}

#[test]
fn the_padding_around_the_grid_and_the_bars_of_tabs_one_after_the_other() {
    let top = Bars::Across { at_the_bottom: false, with_workspaces: true };
    let parts = window_parts((100, 80), 10, 1, top, None, 4);
    assert_eq!((parts.top_bar, parts.workspace_bar), (rect(1, 1, 98, 10), Some(rect(1, 11, 98, 10))));
    assert_eq!(parts.pane_area, rect(1, 21, 98, 58));
    let bottom = Bars::Across { at_the_bottom: true, with_workspaces: true };
    let parts = window_parts((100, 80), 10, 1, bottom, None, 4);
    assert_eq!((parts.project_bar, parts.workspace_bar), (Some(rect(1, 69, 98, 10)), Some(rect(1, 59, 98, 10))));
}

#[test]
fn parts_with_the_tabs_at_the_bottom_and_new_panes_on_top() {
    let bars = Bars::Across { at_the_bottom: true, with_workspaces: true };
    let parts = window_parts((100, 80), 10, 0, bars, Some((BarPlace::Top, 10)), 4);
    assert_eq!(parts.top_bar, rect(0, 0, 100, 10));
    assert_eq!((parts.project_bar, parts.workspace_bar), (Some(rect(0, 70, 100, 10)), Some(rect(0, 60, 100, 10))));
    assert_eq!(parts.kinds_bar, Some(rect(0, 10, 100, 10)));
    assert_eq!(parts.pane_area, rect(0, 20, 100, 40));
}

#[test]
fn a_section_down_the_side_reaches_the_bar_on_top_or_the_corner() {
    // New panes at the left: the bar of workspaces starts after them, and
    // they start under the corner, in two rows.
    let top = Bars::Across { at_the_bottom: false, with_workspaces: true };
    let parts = window_parts((100, 80), 10, 0, top, Some((BarPlace::Left, 20)), 4);
    assert_eq!((parts.kinds_bar, parts.workspace_bar), (Some(rect(0, 20, 20, 60)), Some(rect(20, 10, 80, 10))));
    assert_eq!(parts.pane_area, rect(20, 20, 80, 60));
    // At the right, they reach the bar on top.
    let parts = window_parts((100, 80), 10, 0, top, Some((BarPlace::Right, 20)), 4);
    assert_eq!(parts.kinds_bar, Some(rect(80, 10, 20, 70)));
    // Tabs at the side: they reach it, and the new panes at the bottom
    // stay beside them.
    let side = Bars::Side { at_the_right: false, width: 30, divider: 4 };
    let parts = window_parts((100, 80), 10, 0, side, Some((BarPlace::Bottom, 10)), 4);
    assert_eq!(parts.side_bar.map(|(bar, _)| bar), Some(rect(0, 10, 30, 70)));
    assert_eq!(parts.kinds_bar, Some(rect(34, 70, 66, 10)));
}

#[test]
fn parts_with_the_tabs_at_the_side() {
    let left = Bars::Side { at_the_right: false, width: 30, divider: 4 };
    let parts = window_parts((100, 80), 10, 0, left, None, 4);
    assert_eq!((parts.top_bar, parts.project_bar), (rect(0, 0, 100, 10), None));
    assert_eq!(parts.side_bar, Some((rect(0, 10, 30, 70), rect(30, 10, 4, 70))));
    assert_eq!(parts.pane_area, rect(34, 10, 66, 70));
    let narrow = window_parts((20, 80), 10, 0, left, None, 4);
    assert_eq!(narrow.pane_area.width, 0);
    // At the right, the strip is on the panes' side; the new panes
    // beside it, nearer the panes.
    let right = Bars::Side { at_the_right: true, width: 30, divider: 4 };
    let parts = window_parts((100, 80), 10, 0, right, Some((BarPlace::Right, 20)), 4);
    assert_eq!(parts.side_bar, Some((rect(70, 10, 30, 70), rect(66, 10, 4, 70))));
    assert_eq!(parts.kinds_bar, Some(rect(46, 10, 20, 70)));
    assert_eq!(parts.pane_area, rect(0, 10, 46, 70));
}

#[test]
fn buttons_of_new_panes() {
    let across = kind_buttons(rect(0, 10, 50, 10), 3, false, (20, 10));
    assert_eq!(across, [rect(0, 10, 20, 10), rect(20, 10, 20, 10)]);
    let upright = kind_buttons(rect(0, 10, 30, 25), 3, true, (30, 10));
    assert_eq!(upright, [rect(0, 10, 30, 10), rect(0, 20, 30, 10)]);
    // The drawing in the middle across, and the `+` on its top left corner.
    let icon = new_pane_icon(rect(10, 0, 58, 58));
    assert_eq!((icon.drawing, icon.plus), (rect(26, 8, 26, 26), (27, 12)));
    assert_eq!((icon.arm, icon.thickness, icon.room), (5, 2, rect(20, 5, 14, 14)));
}

#[test]
fn a_list_in_the_middle() {
    let (list, rows) = centred_list_layout(rect(0, 0, 100, 100), 2, 8, 40);
    assert_eq!(list, rect(30, 40, 40, 20));
    assert_eq!(rows, [rect(32, 42, 36, 8), rect(32, 50, 36, 8)]);
}

#[test]
fn at_the_side_each_project_is_a_folder_of_its_workspaces() {
    let (places, folders, add_project) = side_folders(rect(0, 10, 40, 100), &[2, 0, 1], 10, 1);
    let order: Vec<_> = places.iter().map(|place| (place.group, place.workspace)).collect();
    assert_eq!(order, [(0, None), (0, Some(0)), (0, Some(1)), (1, None), (2, None), (2, Some(0))]);
    // The tab, seven tenths of the bar, drawn a padding short of its body,
    // with its workspaces and the row to add one, as wide as the bar; room
    // to the next.
    let first =
        SideFolder { group: 0, tab: rect(0, 10, 28, 9), body: rect(0, 20, 40, 30), add_workspace: rect(0, 40, 40, 10) };
    assert_eq!(folders[0], first);
    assert_eq!((folders[1].tab.y, folders[1].body.height), (54, 10));
    assert_eq!(folders[2].tab, rect(0, 78, 28, 9));
    // What does not fit is left out, the row to add a project too.
    assert_eq!(add_project, Rect::default());
}

#[test]
fn slots() {
    let slots = [(0, rect(0, 0, 10, 10)), (1, rect(10, 0, 10, 10)), (2, rect(0, 10, 10, 10))];
    assert_eq!(slot_at(&slots, 15.0, 50.0, false), Some(1));
    assert_eq!(slot_at(&slots, 50.0, 15.0, true), Some(2));
    assert_eq!(slot_at(&slots, 50.0, 50.0, true), None);
}

#[test]
fn close_button_is_at_the_right_of_the_bar() {
    assert_eq!(close_button(rect(10, 20, 100, 50), 8), rect(102, 20, 8, 8));
    assert_eq!(bar_button(rect(10, 20, 100, 50), 8, BarButton::Menu), rect(10, 20, 8, 8));
    assert_eq!(bar_button(rect(10, 20, 100, 50), 8, BarButton::Control(0)), rect(94, 20, 8, 8));
    assert_eq!(bar_button(rect(10, 20, 100, 50), 8, BarButton::Control(1)), rect(86, 20, 8, 8));
}

#[test]
fn tabs_after_the_title() {
    let (tabs, plus) = tab_layout(rect(0, 0, 200, 10), 40, 2, 50, 0);
    assert_eq!(tabs, vec![rect(40, 0, 50, 10), rect(90, 0, 50, 10)]);
    assert_eq!(plus, rect(140, 0, 10, 10));
    // Narrow: the tabs share what is left.
    let (tabs, plus) = tab_layout(rect(0, 0, 70, 10), 40, 2, 50, 0);
    assert_eq!((tabs[1], plus), (rect(50, 0, 10, 10), rect(60, 0, 10, 10)));
    // Apart, the `+` as far as the tabs: the room between them comes out
    // of their width.
    let (tabs, plus) = tab_layout(rect(0, 0, 82, 10), 40, 2, 50, 6);
    assert_eq!((tabs, plus), (vec![rect(40, 0, 10, 10), rect(56, 0, 10, 10)], rect(72, 0, 10, 10)));
}

#[test]
fn window_buttons_at_the_right() {
    let buttons = window_buttons(rect(0, 0, 200, 10), 10);
    assert_eq!(buttons, [rect(170, 0, 10, 10), rect(180, 0, 10, 10), rect(190, 0, 10, 10)]);
    // Narrow: a third each.
    assert_eq!(window_buttons(rect(0, 0, 24, 10), 10)[2], rect(16, 0, 8, 8));
}

#[test]
fn menus_stay_inside_the_window() {
    let (menu, rows) = menu_layout(rect(90, 0, 10, 10), 3, 10, 40, (100, 100));
    assert_eq!(menu, rect(60, 10, 40, 34));
    assert_eq!(rows[1], rect(62, 22, 36, 10));
    // Too many rows: the ones that fit.
    let (menu, rows) = menu_layout(rect(0, 0, 10, 10), 20, 10, 40, (100, 50));
    assert_eq!((menu.height, rows.len()), (40, 3));
}

#[test]
fn the_panes_side_of_the_bars_of_tabs() {
    for at_the_bottom in [false, true] {
        let parts = window_parts((100, 80), 10, 1, Bars::Across { at_the_bottom, with_workspaces: true }, None, 4);
        let toward_the_panes = if at_the_bottom { Edge::Top } else { Edge::Bottom };
        for bar in [parts.project_bar, parts.workspace_bar].into_iter().flatten() {
            assert_eq!(panes_side(bar, parts.pane_area), toward_the_panes);
        }
    }
}

#[test]
fn the_corner_in_two_rows_under_the_projects_or_in_a_row() {
    let on_top = |with_workspaces| Bars::Across { at_the_bottom: false, with_workspaces };
    let parts = window_parts((200, 100), 10, 1, on_top(true), None, 4);
    assert_eq!(parts.corner, rect(1, 1, 20, 20));
    assert_eq!(
        corner_cells(parts.corner, 4, 10),
        [rect(1, 1, 10, 10), rect(11, 1, 10, 10), rect(1, 11, 10, 10), rect(11, 11, 10, 10)]
    );
    // Its second row, in the workspaces' bar.
    assert_eq!(parts.workspace_bar, Some(rect(1, 11, 198, 10)));
    for bars in [on_top(false), Bars::Across { at_the_bottom: true, with_workspaces: true }] {
        let parts = window_parts((200, 100), 10, 1, bars, None, 4);
        assert_eq!(parts.corner, rect(1, 1, 40, 10));
        assert_eq!(corner_cells(parts.corner, 4, 10)[3], rect(31, 1, 10, 10));
    }
}

#[test]
fn what_is_near_the_window_edges_reaches_them() {
    // A cell 3 in from the top and the right of a window 100 × 80 reaches
    // both; one in the middle stays.
    assert_eq!(reaching_the_edge(rect(87, 3, 10, 10), (100, 80), 4), rect(87, 0, 13, 13));
    assert_eq!(reaching_the_edge(rect(40, 30, 10, 10), (100, 80), 4), rect(40, 30, 10, 10));
}
