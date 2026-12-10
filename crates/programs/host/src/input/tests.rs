use super::bindings::{Action, Bindings, Context, Modifiers, Trigger};
use super::zones::FocusMeans;
use super::*;
use crate::commands::HostCommand;
use crate::window_chrome::{ChromeHit, ShownPane, TabLevel};
use crate::window_layout::{self, BarButton};
use panel_protocol::MouseButton::{Left, Middle};
use panel_protocol::ScrollInput;
use std::sync::LazyLock;
use workbench::arranging::{Arrival, Target};
use workbench::commands::{PaneCommand, TabCommand, TilingCommand};
use workbench::geometry::{Edge, Rect};
use workbench::tiling::{Bounds, Tile, Tiling};

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect { x, y, width, height }
}

/// A side bar 100 wide with two projects (two workspaces and one), and
/// two panes side by side in 400 × 200 at its right, with bars 20 high.
fn chrome() -> WindowChrome {
    let mut chrome = WindowChrome::new(false, vec!["terminal".into()]);
    chrome.size = (500, 200);
    chrome.parts.side_bar = Some((rect(0, 0, 94, 200), rect(94, 0, 6, 200)));
    let (places, folders, add_project) = window_layout::side_folders(rect(0, 0, 94, 200), &[2, 1], 30, 3);
    (chrome.tabs, chrome.side_folders) = (places, folders);
    chrome.pluses = vec![(TabLevel::Project, add_project)];
    chrome.parts.pane_area = rect(100, 0, 400, 200);
    let tiles = vec![
        Tile { leaf: Some(1), bounds: Bounds { right: 0.5, ..Bounds::WHOLE }, pinned: None },
        Tile { leaf: Some(2), bounds: Bounds { left: 0.5, ..Bounds::WHOLE }, pinned: None },
    ];
    chrome.tiling = Tiling::from_tiles(tiles, &[]).unwrap();
    let room = chrome.layout_area();
    chrome.dividers = chrome.tiling.dividers(room);
    chrome.panes = chrome
        .tiling
        .rects(room)
        .into_iter()
        .map(|(key, rect)| ShownPane {
            key,
            rect,
            bar_height: 20,
            floating: false,
            has_menu: true,
            separate: false,
            controls: 0,
            controls_right: 0,
            pin: None,
        })
        .collect();
    chrome
}

/// The table by default, for every scene of the tests.
static BINDINGS: LazyLock<Bindings> = LazyLock::new(Bindings::default);

fn scene(chrome: &WindowChrome, modifiers: Modifiers) -> Scene<'_> {
    Scene {
        bindings: &BINDINGS,
        chrome,
        front: Some((0, 0)),
        focused: Some(1),
        border: None,
        tabs: BarPlace::Left,
        modifiers,
        panel_cursor: &|_| None,
    }
}

fn runs(effects: &[Effect]) -> Vec<Command> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Run(command) => Some(command.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn keys_take_their_exact_modifiers_and_only_while_navigating() {
    use winit::keyboard::KeyCode;
    let bindings = Bindings::default();
    let navigating = [Context::Window, Context::Navigation];
    let find = |contexts: &[Context], code, modifiers| bindings.find(contexts, Trigger::Key(code), modifiers);
    let ctrl_shift = Modifiers::CTRL_SHIFT;
    assert_eq!(find(&[Context::Window], KeyCode::Backspace, ctrl_shift), Some(Action::Navigate));
    assert_eq!(find(&[Context::Window], KeyCode::Backspace, Modifiers { alt: true, ..ctrl_shift }), None);
    assert_eq!(find(&[Context::Window], KeyCode::Backspace, Modifiers::NONE), None);
    assert_eq!(find(&[Context::Window], KeyCode::KeyW, Modifiers::NONE), None);
    assert_eq!(find(&navigating, KeyCode::Backspace, ctrl_shift), Some(Action::PassKey));
    assert_eq!(find(&navigating, KeyCode::KeyW, Modifiers::NONE), Some(Action::FocusTowards(Edge::Top)));
    assert_eq!(find(&navigating, KeyCode::KeyW, Modifiers::SHIFT), Some(Action::FillHoleTowards(Edge::Top)));
    assert_eq!(find(&navigating, KeyCode::ArrowLeft, Modifiers::NONE), Some(Action::FocusTowards(Edge::Left)));
    let ctrl_alt = Modifiers::CTRL_ALT;
    assert_eq!(find(&[Context::Window], KeyCode::ArrowLeft, ctrl_alt), Some(Action::FocusTowards(Edge::Left)));
    assert_eq!(find(&navigating, KeyCode::ArrowUp, ctrl_alt), Some(Action::FocusTowards(Edge::Top)));
    assert_eq!(find(&[Context::Window], KeyCode::KeyA, ctrl_alt), None);
    assert_eq!(find(&[Context::Window], KeyCode::Delete, Modifiers::NONE), None);
    assert_eq!(find(&navigating, KeyCode::Delete, Modifiers::NONE), Some(Action::ClosePane));
    let right = Some(Action::MoveDividerTowards(Edge::Right));
    assert_eq!(find(&navigating, KeyCode::KeyD, ctrl_shift), right);
    assert_eq!(find(&navigating, KeyCode::ArrowRight, ctrl_shift), right);
    let ctrl = Modifiers { ctrl: true, ..Modifiers::NONE };
    assert_eq!(find(&navigating, KeyCode::KeyW, ctrl), Some(Action::MoveDividerPieceTowards(Edge::Top)));
    assert_eq!(find(&[Context::Window], KeyCode::KeyW, ctrl), None);
    assert_eq!(find(&navigating, KeyCode::KeyN, ctrl_shift), Some(Action::PickNewPane));
    assert_eq!(find(&[Context::Window], KeyCode::KeyN, ctrl_shift), None);
    assert_eq!(find(&navigating, KeyCode::Comma, ctrl_shift), Some(Action::OpenSettings));
}

#[test]
fn the_most_concrete_context_with_a_binding_wins() {
    let bindings = Bindings::default();
    let close_button = [Context::Window, Context::Workspace, Context::Pane, Context::PaneBar, Context::PaneCloseButton];
    // The middle button on the bar's close button closes, as on the bar.
    assert_eq!(bindings.find(&close_button, Trigger::Press(Middle), Modifiers::NONE), Some(Action::ClosePane));
    // Dragging from it does nothing: it does not move the pane, as the bar would.
    assert_eq!(bindings.find(&close_button, Trigger::Drag(Left), Modifiers::NONE), None);
    let divider = [Context::Window, Context::Workspace, Context::Divider];
    let ctrl_shift = Modifiers { ctrl: true, ..Modifiers::SHIFT };
    assert_eq!(bindings.find(&divider, Trigger::Drag(Left), ctrl_shift), Some(Action::MoveDividerPiece));
    let ctrl = Modifiers { ctrl: true, ..Modifiers::NONE };
    assert_eq!(bindings.find(&divider, Trigger::Drag(Left), ctrl), Some(Action::MoveDivider));
}

#[test]
fn a_pane_dragged_by_its_bar_to_the_middle_of_another_swaps_with_it() {
    let chrome = chrome();
    let mut pointer = Pointer { position: (150.0, 10.0), ..Pointer::default() };
    let now = Instant::now();
    let pressed = pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), now);
    assert_eq!(runs(&pressed), [PaneCommand::Focus(1).into()]);
    // Not far enough yet.
    pointer.moved((153.0, 10.0), &scene(&chrome, Modifiers::NONE));
    assert_eq!(pointer.dragged_pane(), None);
    pointer.moved((400.0, 100.0), &scene(&chrome, Modifiers::NONE));
    assert_eq!(pointer.dragged_pane(), Some(1));
    let dropped = pointer.released(Left, &scene(&chrome, Modifiers::NONE));
    let swap = PaneCommand::Move { key: 1, target: Target::Pane(2), arrival: Arrival::Swap };
    assert_eq!(runs(&dropped), [swap.into()]);
    assert_eq!(pointer.drag, None);
}

#[test]
fn a_click_on_the_workspace_tab_in_front_renames_it() {
    let chrome = chrome();
    let mut pointer = Pointer::default();
    let now = Instant::now();
    // The first workspace of the first project, in front.
    pointer.position = (5.0, 35.0);
    let shown = TabCommand::ShowWorkspace((0, 0));
    assert_eq!(runs(&pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), now)), [shown.into()]);
    let released = pointer.released(Left, &scene(&chrome, Modifiers::NONE));
    assert_eq!(runs(&released), [HostCommand::Rename.into()]);
    // The second, not in front: it only comes to the front.
    pointer.position = (5.0, 65.0);
    let later = now + DOUBLE_CLICK;
    pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), later);
    assert_eq!(runs(&pointer.released(Left, &scene(&chrome, Modifiers::NONE))), []);
}

#[test]
fn a_divider_moves_with_the_pointer_joins_its_line_when_let_go_and_evens_on_a_double_click() {
    let chrome = chrome();
    let handle = chrome.dividers[0].handle.clone();
    let (x, y) = (chrome.dividers[0].rect.x as f64 + 1.0, 100.0);
    let mut pointer = Pointer { position: (x, y), ..Pointer::default() };
    let now = Instant::now();
    assert_eq!(pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), now), []);
    let moved = pointer.moved((x + 1.0, y), &scene(&chrome, Modifiers::NONE));
    let to = TilingCommand::MoveDivider { handle: handle.clone(), position: x + 1.0, snap_below: 0.0 };
    assert_eq!(runs(&moved), [to.into()]);
    let released = pointer.released(Left, &scene(&chrome, Modifiers::NONE));
    let snap_below = chrome.layout_area().snap as f64;
    let let_go = TilingCommand::MoveDivider { handle: handle.clone(), position: x + 1.0, snap_below };
    assert_eq!(runs(&released), [let_go.into()]);
    let double = pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), now + Duration::from_millis(100));
    assert_eq!(runs(&double), [TilingCommand::EqualizeDivider(handle).into()]);
}

#[test]
fn a_press_on_a_pane_goes_to_its_panel_until_the_button_goes_up() {
    let chrome = chrome();
    let left = chrome.pane(2).unwrap().rect.x as f64;
    let mut pointer = Pointer { position: (400.0, 100.0), ..Pointer::default() };
    let pressed = pointer.pressed(Left, &scene(&chrome, Modifiers::SHIFT), Instant::now());
    assert_eq!(runs(&pressed), [PaneCommand::Focus(2).into()]);
    let Some(Effect::Mouse(2, input)) = pressed.get(1) else { panic!("{pressed:?}") };
    assert_eq!((input.x, input.y, input.action, input.shift), (400.0 - left, 80.0, MouseAction::Press, true));
    // Over the other pane, it is still this one's.
    let moved = pointer.moved((150.0, 100.0), &scene(&chrome, Modifiers::NONE));
    assert!(moved.iter().any(|effect| matches!(effect, Effect::Mouse(2, input) if input.x == 150.0 - left)));
    let released = pointer.released(Left, &scene(&chrome, Modifiers::NONE));
    assert!(matches!(released[..], [Effect::Mouse(2, MouseInput { action: MouseAction::Release, .. })]));
    assert_eq!(pointer.captured, None);
}

#[test]
fn the_middle_button_on_a_bar_closes_its_pane() {
    let chrome = chrome();
    let mut pointer = Pointer { position: (400.0, 10.0), ..Pointer::default() };
    let pressed = pointer.pressed(Middle, &scene(&chrome, Modifiers::NONE), Instant::now());
    assert_eq!(runs(&pressed), [PaneCommand::Close(2).into()]);
}

#[test]
fn with_the_dialog_open_the_pointer_reaches_nothing_out_of_it() {
    let mut chrome = chrome();
    chrome.dialog = Some(rect(350, 50, 100, 100));
    let mut pointer = Pointer { position: (150.0, 100.0), ..Pointer::default() };
    assert_eq!(pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), Instant::now()), []);
    assert_eq!(pointer.scroll(ScrollInput { lines: 3, ..ScrollInput::default() }, &chrome), []);
    let moved = pointer.moved((150.0, 10.0), &scene(&chrome, Modifiers::NONE));
    assert_eq!(moved, [Effect::Cursor(CursorIcon::Default)]);
    // In it, the pane under it gets it as usual.
    pointer.position = (400.0, 100.0);
    assert_eq!(
        runs(&pointer.pressed(Left, &scene(&chrome, Modifiers::NONE), Instant::now())),
        [PaneCommand::Focus(2).into()]
    );
}

#[test]
fn content_a_panel_drags_goes_to_the_pane_that_takes_it_or_to_a_new_one() {
    let chrome = chrome();
    let plain = || scene(&chrome, Modifiers::NONE);
    let drop_at = |takers: &[PaneKey], kind: Option<&str>, to: (f64, f64)| {
        let carried = carrying::Carried { drag: 7, takers: takers.to_vec(), kind: kind.map(String::from) };
        let mut pointer = Pointer { position: (400.0, 100.0), ..Pointer::default() };
        pointer.pressed(Left, &plain(), Instant::now());
        assert!(!pointer.carry(1, carried.clone()), "the button is down on another pane");
        assert!(pointer.carry(2, carried.clone()));
        // The panel is not told where the pointer goes.
        assert!(!pointer.moved(to, &plain()).iter().any(|effect| matches!(effect, Effect::Mouse(..))));
        // Another button neither does anything nor ends it.
        assert_eq!(pointer.pressed(Middle, &plain(), Instant::now()), []);
        assert_eq!(pointer.released(Middle, &plain()), []);
        let dropped = pointer.released(Left, &plain());
        assert!(matches!(dropped[0], Effect::Mouse(2, input) if input.action == MouseAction::Release));
        assert_eq!((pointer.captured, &pointer.carried, pointer.drop_rest), (None, &None, None));
        assert!(!pointer.carry(2, carried), "too late");
        match dropped[1].clone() {
            Effect::ContentDropped { from: 2, drag: 7, landing } => landing,
            other => panic!("{other:?}"),
        }
    };
    let (centre, own, outside) = ((200.0, 100.0), (400.0, 100.0), (900.0, 100.0));
    for kind in [None, Some("text")] {
        assert_eq!(drop_at(&[1], kind, centre), Some(carrying::Landing::Pane(1)));
        // The pane in the middle never closes for it.
        assert_eq!(drop_at(&[], kind, centre), None);
        assert_eq!(drop_at(&[1], kind, own), None);
        assert_eq!(drop_at(&[1], kind, outside), None);
    }
    // Near an edge, a new one, also beside the panel it comes from.
    for (key, near_the_edge) in [(1, (130.0, 100.0)), (2, (470.0, 100.0))] {
        let edge = if key == 1 { Edge::Left } else { Edge::Right };
        let new = carrying::Landing::NewPane("text".into(), Target::Pane(key), Arrival::Beside(edge));
        assert_eq!(drop_at(&[1], Some("text"), near_the_edge), Some(new));
    }
    // With no kind to open, all of the pane takes it.
    assert_eq!(drop_at(&[1], None, (130.0, 100.0)), Some(carrying::Landing::Pane(1)));
}

#[test]
fn a_separate_window_goes_through_the_same_table_its_bar_being_its_title_bar() {
    let pane = ShownPane {
        key: 7,
        rect: rect(0, 0, 400, 300),
        bar_height: 20,
        floating: false,
        has_menu: true,
        separate: true,
        controls: 0,
        controls_right: 0,
        pin: None,
    };
    let chrome = WindowChrome::of_separate(pane, (400, 300), 1.0, true);
    let scene = Scene { front: None, focused: Some(7), ..scene(&chrome, Modifiers::NONE) };
    let now = Instant::now();
    let press = |position, button| {
        let mut pointer = Pointer { position, ..Pointer::default() };
        let pressed = pointer.pressed(button, &scene, now);
        (pointer, pressed)
    };
    // The left button on the bar moves the window, and the right one shows
    // the desktop's menu for it; the middle one closes the pane, as anywhere.
    assert_eq!(press((150.0, 10.0), Left).1, [Effect::MoveWindow]);
    assert_eq!(press((150.0, 10.0), MouseButton::Right).1, [Effect::WindowMenu(150.0, 10.0)]);
    assert_eq!(runs(&press((150.0, 10.0), Middle).1), [PaneCommand::Close(7).into()]);
    // ≡ opens the pane's menu when let go, as in the main window.
    let menu = pane.bar_button(BarButton::Menu);
    let (mut pointer, pressed) = press((menu.x as f64 + 2.0, 10.0), Left);
    assert_eq!(pressed, []);
    assert_eq!(pointer.released(Left, &scene), [Effect::OpenMenu(MenuButton::Pane(7))]);
    // On its content, the panel gets it, with no focus to give.
    let (_, pressed) = press((150.0, 100.0), Left);
    assert!(matches!(pressed.as_slice(), [Effect::Mouse(7, _)]), "{pressed:?}");
}

#[test]
fn a_control_of_a_pane_bar_is_pressed_by_a_click() {
    let pane = ShownPane {
        key: 7,
        rect: rect(0, 0, 400, 300),
        bar_height: 20,
        floating: false,
        has_menu: true,
        separate: true,
        controls: 2,
        controls_right: 300,
        pin: None,
    };
    let chrome = WindowChrome::of_separate(pane, (400, 300), 1.0, true);
    let scene = Scene { front: None, focused: Some(7), ..scene(&chrome, Modifiers::NONE) };
    let second = pane.bar_button(BarButton::Control(1));
    let mut pointer = Pointer { position: (second.x as f64 + 2.0, 10.0), ..Pointer::default() };
    assert_eq!(pointer.pressed(Left, &scene, Instant::now()), []);
    assert_eq!(runs(&pointer.released(Left, &scene)), [HostCommand::PressControl(7, 1).into()]);
}

#[test]
fn the_pushpin_of_a_pane_bar_pins_it_with_a_click() {
    let pane = ShownPane {
        key: 7,
        rect: rect(0, 0, 400, 300),
        bar_height: 20,
        floating: false,
        has_menu: true,
        separate: true,
        controls: 0,
        controls_right: 300,
        pin: Some(rect(300, 0, 20, 20)),
    };
    let chrome = WindowChrome::of_separate(pane, (400, 300), 1.0, true);
    let scene = Scene { front: None, focused: Some(7), ..scene(&chrome, Modifiers::NONE) };
    let mut pointer = Pointer { position: (305.0, 10.0), ..Pointer::default() };
    assert_eq!(pointer.pressed(Left, &scene, Instant::now()), []);
    assert_eq!(runs(&pointer.released(Left, &scene)), [PaneCommand::TogglePinned(7).into()]);
}

#[test]
fn the_keys_give_the_focus_to_tabs_pluses_and_new_panes_lit_as_under_the_pointer() {
    use crate::window_chrome::Stop;
    let mut chrome = chrome();
    chrome.kind_buttons = vec![rect(100, 0, 30, 30)];
    let focusable: Vec<bool> =
        [ChromeHit::Tab(TabLevel::Project, 0), ChromeHit::Plus(TabLevel::Project), ChromeHit::NewPane(0)]
            .into_iter()
            .map(|part| chrome.focusable_rect(part).is_some())
            .collect();
    assert_eq!(focusable, [true, true, true]);
    assert_eq!(chrome.focusable_rect(ChromeHit::Close(TabLevel::Project, 0)), None);
    // A tab gets the focus by the keys alone; a pane, by a click too.
    assert_eq!(Zone::Tab(TabLevel::Project, 0).focused_by(), [FocusMeans::Keys]);
    assert_eq!(Zone::PaneContent(1).focused_by(), [FocusMeans::Click, FocusMeans::Keys]);
    // From the left pane, leftwards: the row of the side bar beside it.
    let left = chrome.panes[0].rect;
    let Some(Stop::Part(part)) = chrome.stop_towards((left, None), Edge::Left, false) else {
        panic!("no part at the left")
    };
    assert!(matches!(part, ChromeHit::Tab(..) | ChromeHit::Plus(_)));
    // And back, into the tiling.
    let from = chrome.focusable_rect(part).unwrap();
    assert_eq!(chrome.stop_towards((from, None), Edge::Right, true), Some(Stop::Pane(1)));
    let tab = ChromeHit::Tab(TabLevel::Workspace(0), 1);
    assert_eq!(Lit::of_part(tab, &chrome).tab, Some((TabLevel::Workspace(0), 1)));
    let under_the_pointer = Lit { plus: Some(TabLevel::Project), ..Lit::default() };
    let both = under_the_pointer.and(Lit::of_part(tab, &chrome));
    assert_eq!((both.plus, both.tab), (Some(TabLevel::Project), Some((TabLevel::Workspace(0), 1))));
}

#[test]
fn the_keys_come_into_the_new_panes_at_the_first_and_go_along_them() {
    use crate::window_chrome::Stop;
    let mut chrome = chrome();
    // A row of tiles under the panes, the last under the middle of the
    // right one.
    chrome.kind_buttons = (0..10).map(|index| rect(100 + index * 40, 200, 30, 30)).collect();
    let right = chrome.panes[1].rect;
    let first = Some(Stop::Part(ChromeHit::NewPane(0)));
    assert_eq!(chrome.stop_towards((right, None), Edge::Bottom, false), first);
    let from = (chrome.kind_buttons[0], Some(ChromeHit::NewPane(0)));
    assert_eq!(chrome.stop_towards(from, Edge::Right, true), Some(Stop::Part(ChromeHit::NewPane(1))));
}

#[test]
fn enter_and_delete_on_a_part_with_the_focus_do_what_the_mouse_does_there() {
    use winit::keyboard::KeyCode;
    let chrome = chrome();
    let scene = scene(&chrome, Modifiers::NONE);
    let mut pointer = Pointer::default();
    let mut key = |zone: Zone, code| {
        let contexts = [vec![Context::Navigation], zone.contexts()].concat();
        let action = BINDINGS.find(&contexts, Trigger::Key(code), Modifiers::NONE).unwrap();
        runs(&pointer.act(action, &zone, scene.front, &scene))
    };
    let tab = Zone::Tab(TabLevel::Workspace(0), 1);
    assert_eq!(key(tab.clone(), KeyCode::Enter), [TabCommand::ShowWorkspace((0, 1)).into()]);
    assert_eq!(key(tab, KeyCode::Delete), [TabCommand::CloseWorkspace((0, 1)).into()]);
    let after_all =
        PaneCommand::New { kind: "terminal".into(), place: workbench::commands::NewPanePlace::Beside(None) };
    assert_eq!(key(Zone::NewPane(0), KeyCode::Enter), [after_all.into()]);
}
