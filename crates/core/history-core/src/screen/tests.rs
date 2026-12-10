//! The keys, the pointer and what is in sight.

use super::*;
use crate::lanes::basic::Basic;
use crate::model::CommitId;
use crate::ports::Request;
use crate::session::tests::{answer, page, state, Bench};

const LAYOUT: Layout = Layout { branches: 100, top: 20, row_height: 10, page: 5, width: 800, height: 80 };

/// Twenty commits, with two files changed if `changes`.
fn screen(changes: bool) -> (Bench, Screen) {
    let bench = Bench::default();
    let mut screen = Screen::new(Box::new(bench.clone()), Box::new(Basic), Box::new(bench.clone()));
    screen.layout = LAYOUT;
    screen.handle([Answer::State(Ok(state("c0", if changes { 2 } else { 0 }))), answer(2, page(0..20, false))]);
    (bench, screen)
}

fn key(screen: &mut Screen, name: &str) -> bool {
    screen.key(&KeyInput { key: Some(name.into()), ..KeyInput::default() })
}

fn write(screen: &mut Screen, text: &str) -> bool {
    screen.key(&KeyInput { text: Some(text.into()), ..KeyInput::default() })
}

fn press(screen: &mut Screen, button: MouseButton, (x, y): (i32, i32), time: u64) {
    let mouse =
        MouseInput { x: x.into(), y: y.into(), action: MouseAction::Press, button: Some(button), ..Default::default() };
    screen.mouse(&mouse, Duration::from_millis(time));
}

fn shows(id: &str) -> Vec<Effect> {
    vec![Effect::Show(Some(CommitId::new(id)))]
}

#[test]
fn the_selection_is_kept_in_sight() {
    let (_, mut screen) = screen(false);
    key(&mut screen, "End");
    assert_eq!((screen.top, screen.session.selected_index()), (15, Some(19)));
    key(&mut screen, "PageUp");
    assert_eq!((screen.top, screen.session.selected_index()), (14, Some(14)));
    key(&mut screen, "Home");
    write(&mut screen, "j");
    assert_eq!((screen.top, screen.session.selected_index()), (0, Some(1)));
}

#[test]
fn enter_and_the_double_click_show_a_commit() {
    let (_, mut screen) = screen(true);
    key(&mut screen, "Home");
    key(&mut screen, "Enter");
    assert_eq!(screen.take_effects(), [Effect::Show(None)]);
    press(&mut screen, MouseButton::Left, (300, 35), 0);
    press(&mut screen, MouseButton::Left, (300, 35), 300);
    assert_eq!(screen.take_effects(), shows("c0"));
    press(&mut screen, MouseButton::Left, (300, 45), 1000);
    press(&mut screen, MouseButton::Left, (300, 45), 2000);
    press(&mut screen, MouseButton::Left, (300, 55), 2100);
    assert_eq!(screen.take_effects(), []);
}

#[test]
fn the_wheel_moves_what_is_under_the_pointer() {
    let (_, mut screen) = screen(false);
    screen.mouse(&MouseInput { x: 300.0, y: 40.0, ..Default::default() }, Duration::ZERO);
    screen.scroll(3);
    assert_eq!(screen.top, 3);
    screen.scroll(100);
    assert_eq!(screen.top, 15);
    screen.scroll(-100);
    assert_eq!(screen.top, 0);
}

#[test]
fn what_is_in_sight_stays_when_something_arrives() {
    let (_, mut screen) = screen(false);
    screen.mouse(&MouseInput { x: 300.0, y: 40.0, ..Default::default() }, Duration::ZERO);
    screen.scroll(7);
    screen.handle([Answer::State(Ok(state("c0", 1)))]);
    assert_eq!(screen.top, 8);
}

#[test]
fn the_filter_is_written() {
    let (_, mut screen) = screen(false);
    assert_eq!(screen.text_area(), None);
    write(&mut screen, "/");
    assert!(screen.text_area().is_some());
    // The keys of the actions are text there.
    for text in ["t", " ", "c", "1", "y"] {
        write(&mut screen, text);
    }
    assert_eq!((screen.session.row_count(), screen.session.view().filter.as_str()), (0, "t c1y"));
    key(&mut screen, "Backspace");
    assert_eq!(screen.session.row_count(), 11);
    key(&mut screen, "Enter");
    assert_eq!(screen.text_area(), None);
    key(&mut screen, "Enter");
    assert_eq!(screen.take_effects(), shows("c1"));
    key(&mut screen, "Escape");
    assert_eq!((screen.session.row_count(), screen.filter.as_str()), (20, ""));
}

#[test]
fn branches_with_the_keys_and_the_pointer() {
    let (bench, mut screen) = screen(false);
    bench.asked.take();
    let load = |number, query| vec![Request::Load { number, query, count: 500 }];
    press(&mut screen, MouseButton::Left, (50, 35), 0);
    assert_eq!(bench.asked.take(), load(3, Query::Reference("refs/heads/main".into())));
    key(&mut screen, "ArrowUp");
    assert_eq!(bench.asked.take(), load(4, Query::All));
    key(&mut screen, "Tab");
    key(&mut screen, "Tab");
    key(&mut screen, "ArrowDown");
    assert_eq!(bench.asked.take(), load(5, Query::Reference("refs/heads/main".into())));
}

#[test]
fn the_menu_does_the_same_as_the_keys() {
    let (_, mut screen) = screen(false);
    press(&mut screen, MouseButton::Right, (300, 45), 0);
    assert_eq!(screen.session.selected_index(), Some(2));
    // As when it is painted.
    let asked = screen.menu_asked.take().unwrap();
    let actions: Vec<Action> = actions::available(&screen.session).iter().map(|entry| entry.action).collect();
    let place = LAYOUT.menu_at(asked, 100, actions.len());
    assert!(place.y >= 0);
    screen.menu = Some(Menu { place, actions, at: None });
    let show = (place.x + 5, place.y + 5);
    press(&mut screen, MouseButton::Left, show, 0);
    assert_eq!(screen.take_effects(), shows("c2"));
    assert!(screen.menu.is_none());
}

#[test]
fn pressing_outside_the_menu_only_closes_it() {
    let (_, mut screen) = screen(false);
    let place = MenuPlace { x: 300, y: 30, width: 100, rows: 1 };
    screen.menu = Some(Menu { place, actions: vec![Action::Show], at: Some(0) });
    press(&mut screen, MouseButton::Left, (600, 65), 0);
    assert!(screen.menu.is_none() && screen.take_effects().is_empty());
    assert_eq!(screen.session.selected_index(), Some(0));
}

#[test]
fn keys_with_modifiers_are_not_taken() {
    let (_, mut screen) = screen(false);
    assert!(!screen.key(&KeyInput { text: Some("y".into()), ctrl: true, ..KeyInput::default() }));
}
