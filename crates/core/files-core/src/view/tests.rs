//! The keys, the pointer and what is in sight, with a disk in memory.

use super::paint::{entry_of, shown_name};
use super::*;
use crate::listing::EntryKind;
use crate::session::fake_disk::{plain, SharedDisk};
use color_theme::Theme;
use file_icons::Entry;
use pixel_canvas::Canvas;
use std::path::Path;

const GEOMETRY: Geometry = Geometry { top: 4, row_height: 20, left: 6, indent: 16, page: 5, drag_start: 6 };

struct Bench {
    disk: SharedDisk,
    view: View,
}

/// `/p` with a folder `a` of two files and `files` files, and five rows in
/// sight.
fn bench(files: usize) -> Bench {
    let disk = SharedDisk::default();
    for folder in ["/p", "/p/a"] {
        disk.0.borrow_mut().make_folder(folder);
    }
    for file in ["/p/a/one", "/p/a/two"] {
        disk.0.borrow_mut().make_file(file);
    }
    for number in 0..files {
        disk.0.borrow_mut().make_file(&format!("/p/file-{number:02}"));
    }
    let mut view = View::new(Session::new("/p".into(), disk.ports()), None);
    view.geometry = GEOMETRY;
    let mut bench = Bench { disk, view };
    bench.settle();
    bench
}

impl Bench {
    fn settle(&mut self) {
        for _ in 0..5 {
            let notices: Vec<Event> = self.disk.0.borrow_mut().notices.drain(..).map(Event::Notice).collect();
            self.view.handle(notices);
            loop {
                let done = self.disk.0.borrow_mut().work();
                let Some(done) = done else { break };
                self.view.handle([Event::Done(done)]);
            }
            self.disk.0.borrow_mut().now += Duration::from_millis(100);
        }
    }

    fn key(&mut self, name: &str) -> String {
        assert!(self.view.key(&KeyInput { key: Some(name.into()), ..KeyInput::default() }));
        self.settle();
        self.selected()
    }

    fn selected(&self) -> String {
        plain(self.view.session.tree().selected())
    }

    fn press(&mut self, x: f64, y: f64, time: u64) -> bool {
        let button = Some(MouseButton::Left);
        let mouse = MouseInput { x, y, action: MouseAction::Press, button, ..MouseInput::default() };
        let done = self.view.mouse(&mouse, Duration::from_millis(time));
        self.settle();
        done
    }

    fn first_in_sight(&self) -> String {
        plain(&self.view.session.rows()[self.view.top].path)
    }
}

#[test]
fn the_keys_move_unfold_and_fold() {
    let mut bench = bench(2);
    assert_eq!(bench.selected(), "/p");
    assert_eq!(bench.key("ArrowUp"), "/p");
    assert_eq!(bench.key("ArrowRight"), "/p/a");
    assert_eq!(bench.key("ArrowRight"), "/p/a");
    assert_eq!(bench.key("ArrowRight"), "/p/a/one");
    assert_eq!(bench.key("ArrowRight"), "/p/a/one");
    assert_eq!(bench.key("ArrowDown"), "/p/a/two");
    assert_eq!(bench.key("ArrowLeft"), "/p/a");
    assert_eq!(bench.key("ArrowLeft"), "/p/a");
    assert_eq!(bench.view.session.rows().len(), 4);
    assert_eq!(bench.key("ArrowLeft"), "/p");
    assert_eq!(bench.key("End"), "/p/file-01");
    assert_eq!(bench.key("ArrowDown"), "/p/file-01");
    assert_eq!(bench.key("Home"), "/p");
}

#[test]
fn other_keys_are_not_the_trees() {
    let mut bench = bench(0);
    assert!(!bench.view.key(&KeyInput { text: Some("q".into()), ..KeyInput::default() }));
    let with_ctrl = KeyInput { key: Some("ArrowDown".into()), ctrl: true, ..KeyInput::default() };
    assert!(!bench.view.key(&with_ctrl));
}

#[test]
fn what_is_selected_by_key_comes_into_sight() {
    let mut bench = bench(20);
    assert_eq!(bench.key("PageDown"), "/p/file-03");
    assert_eq!(bench.first_in_sight(), "/p/a");
    assert_eq!(bench.key("End"), "/p/file-19");
    assert_eq!(bench.first_in_sight(), "/p/file-15");
    assert_eq!(bench.key("PageUp"), "/p/file-14");
    assert_eq!(bench.first_in_sight(), "/p/file-14");
}

#[test]
fn the_wheel_moves_what_is_in_sight_and_not_the_selection() {
    let mut bench = bench(20);
    assert!(bench.view.scroll(3));
    assert_eq!((bench.first_in_sight().as_str(), bench.selected().as_str()), ("/p/file-01", "/p"));
    assert!(bench.view.scroll(100));
    assert_eq!(bench.first_in_sight(), "/p/file-15");
    assert!(!bench.view.scroll(1));
}

#[test]
fn what_is_in_sight_stays_when_the_disk_changes() {
    let mut bench = bench(20);
    bench.view.scroll(3);
    bench.disk.0.borrow_mut().make_file("/p/early");
    bench.settle();
    assert_eq!(bench.first_in_sight(), "/p/file-01");
    // But at the top, it stays at the top.
    bench.view.scroll(-100);
    bench.disk.0.borrow_mut().make_file("/p/earlier");
    bench.settle();
    assert_eq!(bench.first_in_sight(), "/p");
}

#[test]
fn a_press_selects_the_arrow_unfolds_and_so_does_a_double_click() {
    let mut bench = bench(2);
    // The row of `/p/a` goes from 24 to 43, and its arrow from 22 to 37.
    assert!(bench.press(60.0, 24.0, 0));
    assert_eq!((bench.selected().as_str(), bench.view.session.rows().len()), ("/p/a", 4));
    // Too late for a double click, and then in time.
    assert!(bench.press(60.0, 30.0, 400));
    assert_eq!(bench.view.session.rows().len(), 4);
    assert!(bench.press(60.0, 43.0, 799));
    assert_eq!(bench.view.session.rows().len(), 6);
    // A third press is not another double click.
    assert!(bench.press(60.0, 30.0, 900));
    assert_eq!(bench.view.session.rows().len(), 6);
    bench.press(60.0, 63.0, 2000);
    assert_eq!(bench.selected(), "/p/a/one");
    assert!(bench.press(22.0, 30.0, 3000));
    assert_eq!((bench.selected().as_str(), bench.view.session.rows().len()), ("/p/a", 4));
    assert!(!bench.press(60.0, 300.0, 4000) && !bench.press(60.0, 1.0, 4000));
}

#[test]
fn a_double_click_on_a_file_opens_it_in_a_new_tab_once_no_third_press_comes() {
    let mut bench = bench(1);
    let opening = |new_tab| Some(Opening { path: "/p/file-00".into(), new_tab });
    bench.press(60.0, 50.0, 0);
    bench.press(60.0, 50.0, 100);
    assert_eq!((bench.selected().as_str(), bench.view.session.rows().len()), ("/p/file-00", 3));
    assert_eq!(bench.view.take_opening(), None);
    assert!(bench.view.next_due().is_some_and(|due| due <= Duration::from_millis(500)));
    bench.view.tick(Duration::from_millis(499));
    assert_eq!(bench.view.take_opening(), None);
    bench.view.tick(Duration::from_millis(500));
    assert_eq!(bench.view.take_opening(), opening(true));
    // A triple click opens it instead of what the pane shows, and no new tab.
    bench.press(60.0, 50.0, 1000);
    bench.press(60.0, 50.0, 1100);
    bench.press(60.0, 50.0, 1400);
    assert_eq!(bench.view.take_opening(), opening(false));
    bench.view.tick(Duration::from_millis(2000));
    assert_eq!(bench.view.take_opening(), None);
    // A fourth press starts again.
    bench.press(60.0, 50.0, 1500);
    bench.view.tick(Duration::from_millis(3000));
    assert_eq!(bench.view.take_opening(), None);
}

#[test]
fn enter_opens_a_file_in_a_new_tab_and_with_shift_instead_of_what_is_shown() {
    let mut bench = bench(1);
    let enter = |shift| KeyInput { key: Some("Enter".into()), shift, ..KeyInput::default() };
    // On a folder, nothing.
    assert!(!bench.view.key(&enter(false)));
    bench.key("ArrowDown");
    bench.key("ArrowDown");
    assert!(bench.view.key(&enter(false)));
    assert_eq!(bench.view.take_opening(), Some(Opening { path: "/p/file-00".into(), new_tab: true }));
    assert!(bench.view.key(&enter(true)));
    assert_eq!(bench.view.take_opening(), Some(Opening { path: "/p/file-00".into(), new_tab: false }));
}

#[test]
fn a_name_is_shown_in_one_line() {
    let row =
        |path: &Path| Row { path: path.to_path_buf(), depth: 0, kind: EntryKind::File, unfolded: false, problem: None };
    assert_eq!(shown_name(&row(Path::new("/p/two\nlines"))), "two\u{fffd}lines");
    assert_eq!(shown_name(&row(Path::new("/"))), "/");
}

#[test]
fn a_file_is_dragged_once_far_enough_with_the_button_down() {
    let mut bench = bench(1);
    let mut mouse = |x, y, action| {
        let button = (action != MouseAction::Move).then_some(MouseButton::Left);
        bench.view.mouse(&MouseInput { x, y, action, button, ..MouseInput::default() }, Duration::ZERO);
        bench.view.take_dragged().map(|path| plain(&path))
    };
    // `/p/file-00` goes from 44 to 63.
    assert_eq!(mouse(60.0, 50.0, MouseAction::Press), None);
    assert_eq!(mouse(66.0, 50.0, MouseAction::Move), None);
    assert_eq!(mouse(67.0, 50.0, MouseAction::Move), Some("/p/file-00".into()));
    assert_eq!(mouse(90.0, 50.0, MouseAction::Move), None);
    // Let go, it is not dragged any more; and a folder never is.
    mouse(60.0, 50.0, MouseAction::Press);
    mouse(60.0, 50.0, MouseAction::Release);
    assert_eq!(mouse(90.0, 50.0, MouseAction::Move), None);
    mouse(60.0, 30.0, MouseAction::Press);
    assert_eq!(mouse(90.0, 30.0, MouseAction::Move), None);
}

#[test]
fn a_row_has_the_icon_of_what_it_is() {
    let row = |kind, unfolded| Row { path: "/p/one".into(), depth: 0, kind, unfolded, problem: None };
    let file = Entry::File("one");
    let folder = |open| Entry::Folder { name: "one", open };
    assert_eq!(entry_of(&row(EntryKind::File, false), "one"), file);
    assert_eq!(entry_of(&row(EntryKind::Link, false), "one"), file);
    assert_eq!(entry_of(&row(EntryKind::Folder, true), "one"), folder(true));
    assert_eq!(entry_of(&row(EntryKind::LinkToFolder, false), "one"), folder(false));
}

/// Says what it was asked to paint, and where, and paints nothing.
#[derive(Default, Clone)]
struct ToldIcons(std::rc::Rc<std::cell::RefCell<Vec<String>>>);

impl Icons for ToldIcons {
    fn paint(&mut self, _: &mut Canvas, entry: &Entry, place: (i32, i32), side: u32, theme: Theme) {
        self.0.borrow_mut().push(format!("{entry:?} {place:?} {side} {theme:?}"));
    }
}

#[test]
fn each_row_in_sight_has_its_icon_after_its_arrow() {
    let told = ToldIcons::default();
    let mut bench = bench(20);
    let mut pixels = [0; 1];
    let mut canvas = Canvas { pixels: &mut pixels, width: 1, height: 1 };
    // Without icons, nothing.
    bench.view.paint_icons(&mut canvas, 16, 2, Theme::Light);
    bench.view.icons = Some(Box::new(told.clone()));
    bench.view.paint_icons(&mut canvas, 16, 2, Theme::Light);
    let asked = told.0.take();
    // The five that fit whole and the one that is cut.
    assert_eq!(asked.len(), 6);
    assert_eq!(asked[0], "Folder { name: \"p\", open: true } (24, 6) 16 Light");
    assert_eq!(asked[1], "Folder { name: \"a\", open: false } (40, 26) 16 Light");
    assert_eq!(asked[2], "File(\"file-00\") (40, 46) 16 Light");
    bench.view.scroll(3);
    bench.view.paint_icons(&mut canvas, 16, 2, Theme::Dark);
    assert_eq!(told.0.take()[0], "File(\"file-01\") (40, 6) 16 Dark");
}
