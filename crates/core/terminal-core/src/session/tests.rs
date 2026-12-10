//! A session with false pieces, which write down what is asked of them:
//! what reaches the program (the PTY) and the clock, from keys, pastes, the
//! pointer and the end of the program.

use super::*;
use crate::engine::{Autoscroll, Modes, MouseTracking, Screen, Select, Selecting};
use crate::glyphs::Glyph;
use crate::keys::Basic as BasicKeys;
use color_theme::DARK;
use panel_protocol::{KeyInput, MouseAction, MouseButton, MouseInput};
use std::cell::RefCell;
use std::rc::Rc;

/// What the false pieces were asked, in order.
type Log = Rc<RefCell<Vec<String>>>;

struct FalseEngine {
    log: Log,
    modes: Modes,
    /// The OSC sequences written, which it knows none of.
    unknown: Vec<Vec<u8>>,
}

impl Engine for FalseEngine {
    fn write(&mut self, bytes: &[u8]) {
        self.log.borrow_mut().push(format!("engine write {}", String::from_utf8_lossy(bytes)));
        if let Some(sequence) = bytes.strip_prefix(b"\x1b]").and_then(|rest| rest.strip_suffix(b"\x07")) {
            self.unknown.push(sequence.to_vec());
        }
    }
    fn take_unknown_sequences(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.unknown)
    }
    fn resize(&mut self, columns: u16, rows: u16, cell_width: u32, cell_height: u32) {
        self.log.borrow_mut().push(format!("engine resize {columns}x{rows} {cell_width}x{cell_height}"));
    }
    fn snapshot(&mut self, _cells: &mut [Cell], _columns: u16, _rows: u16) -> Option<Screen> {
        None
    }
    fn title(&self) -> Option<String> {
        None
    }
    fn scroll(&mut self, rows: i32) {
        self.log.borrow_mut().push(format!("engine scroll {rows}"));
    }
    fn alt_screen(&self) -> bool {
        false
    }
    fn set_colors(&mut self, _foreground: u32, _background: u32, _ansi: &[u32; 16]) {}
    fn modes(&self) -> Modes {
        self.modes
    }
    /// A drag always goes past the top edge.
    fn select(&mut self, step: Select, _x: f64, _y: f64, _geometry: &Geometry) -> Selecting {
        let autoscroll = if step == Select::Drag { Autoscroll::Up } else { Autoscroll::None };
        Selecting { selected: true, autoscroll }
    }
}

struct FalsePty(Log);

impl Pty for FalsePty {
    fn write(&mut self, bytes: &[u8]) {
        self.0.borrow_mut().push(format!("pty write {}", String::from_utf8_lossy(bytes)));
    }
    fn resize(&mut self, columns: u16, rows: u16, width_in_pixels: u16, height_in_pixels: u16) {
        self.0.borrow_mut().push(format!("pty resize {columns}x{rows} {width_in_pixels}x{height_in_pixels}"));
    }
}

struct FalseTimer(Log);

impl Timer for FalseTimer {
    fn autoscroll(&self, on: bool) {
        self.0.borrow_mut().push(format!("timer autoscroll {on}"));
    }
    fn blink(&self, on: bool) {
        self.0.borrow_mut().push(format!("timer blink {on}"));
    }
}

/// Cells of 8×16 pixels and nothing to draw.
struct FalseGlyphs;

impl Glyphs for FalseGlyphs {
    fn set_size(&mut self, _pixel_size: f32) -> CellSize {
        CellSize { width: 8, height: 16, baseline: 12 }
    }
    fn glyph(&mut self, _text: &crate::engine::Grapheme, _bold: bool, _italic: bool) -> Option<&Glyph> {
        None
    }
}

/// A session of 100×25 cells, with `modes` and `on_exit`, and the log of its
/// pieces, empty.
fn started_session(modes: Modes, on_exit: OnExit) -> (Session, Log) {
    let log = Log::default();
    let pieces = Pieces {
        engine: Box::new(FalseEngine { log: log.clone(), modes, unknown: Vec::new() }),
        keys: Box::new(BasicKeys),
        mouse: crate::mouse::open_basic().expect("the basic mouse"),
        glyphs: Box::new(FalseGlyphs),
    };
    let options = Options { font_size: 14.0, ligatures: false, on_exit };
    let mut session =
        Session::new(pieces, Box::new(FalsePty(log.clone())), Box::new(FalseTimer(log.clone())), options, &DARK);
    // 8 pixels of padding on each side.
    session.resize(816, 416, 1.0);
    log.borrow_mut().clear();
    (session, log)
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

fn letter(text: &str) -> KeyInput {
    KeyInput { text: Some(text.into()), code: Some(format!("Key{}", text.to_uppercase())), ..Default::default() }
}

fn pointer(action: MouseAction, y: f64) -> MouseInput {
    MouseInput { x: 40.0, y, action, button: Some(MouseButton::Left), shift: false, ctrl: false, alt: false }
}

#[test]
fn the_grid_fits_the_surface_and_the_program_hears_its_size() {
    let (mut session, log) = started_session(Modes::default(), OnExit::Ask);
    session.resize(1616, 816, 1.0);
    assert_eq!(taken(&log), ["engine resize 200x50 8x16", "pty resize 200x50 1600x800"]);
    // The same grid: nothing to tell.
    session.resize(1620, 820, 1.0);
    assert_eq!(taken(&log), Vec::<String>::new());
}

#[test]
fn typing_goes_back_to_the_bottom_and_reaches_the_program() {
    let (mut session, log) = started_session(Modes::default(), OnExit::Ask);
    assert!(session.key(&letter("a")));
    assert_eq!(taken(&log), ["engine scroll 0", "pty write a"]);
}

#[test]
fn a_paste_reaches_the_program_framed_when_it_asks() {
    let (mut session, log) = started_session(Modes::default(), OnExit::Ask);
    assert!(session.paste("hello"));
    assert_eq!(taken(&log), ["engine scroll 0", "pty write hello"]);
    assert!(!session.paste(""));
    assert_eq!(taken(&log), Vec::<String>::new());

    let (mut session, log) = started_session(Modes { bracketed_paste: true, ..Modes::default() }, OnExit::Ask);
    session.paste("hello");
    assert_eq!(taken(&log), ["engine scroll 0", "pty write \x1b[200~hello\x1b[201~"]);
}

#[test]
fn the_program_hears_the_focus_only_when_it_asks() {
    let (mut session, log) = started_session(Modes::default(), OnExit::Ask);
    session.focus(true);
    assert_eq!(taken(&log), Vec::<String>::new());

    let (mut session, log) = started_session(Modes { focus_events: true, ..Modes::default() }, OnExit::Ask);
    session.focus(true);
    session.focus(false);
    assert_eq!(taken(&log), ["pty write \x1b[I", "pty write \x1b[O"]);
}

#[test]
fn a_selection_dragged_past_the_edge_runs_the_clock_until_released() {
    let (mut session, log) = started_session(Modes::default(), OnExit::Ask);
    session.mouse(&pointer(MouseAction::Press, 100.0));
    session.mouse(&pointer(MouseAction::Move, 0.0));
    session.mouse(&pointer(MouseAction::Release, 0.0));
    let clock: Vec<String> = taken(&log).into_iter().filter(|call| call.starts_with("timer")).collect();
    assert_eq!(
        clock,
        ["timer autoscroll false", "timer autoscroll true", "timer autoscroll false", "timer autoscroll false"]
    );
}

#[test]
fn when_the_program_tracks_the_mouse_a_press_goes_to_it_and_selects_nothing() {
    let modes = Modes { mouse_tracking: MouseTracking::Normal, ..Modes::default() };
    let (mut session, log) = started_session(modes, OnExit::Ask);
    assert!(!session.mouse(&pointer(MouseAction::Press, 100.0)));
    let calls = taken(&log);
    assert!(calls.iter().any(|call| call.starts_with("pty write \x1b[M")), "{calls:?}");
    assert!(!calls.iter().any(|call| call.starts_with("timer")), "{calls:?}");
}

#[test]
fn once_the_program_ends_keys_go_to_the_exit_line_and_not_to_the_pty() {
    let ended = || Exit { program: "shell".into(), code: 1, signal: None, error: None };
    let (mut session, log) = started_session(Modes::default(), OnExit::Ask);
    session.wake(b"", Some(ended()), true);
    log.borrow_mut().clear();
    assert!(session.key(&letter("l")));
    assert!(session.key(&letter("s")));
    assert!(!taken(&log).iter().any(|call| call.starts_with("pty")));
    session.key(&KeyInput { key: Some("Enter".into()), ..Default::default() });
    assert_eq!(session.take_after_exit(), Some(AfterExit::Run("ls".into())));

    let (mut session, _) = started_session(Modes::default(), OnExit::Close);
    session.wake(b"", Some(ended()), true);
    assert_eq!(session.take_after_exit(), Some(AfterExit::Close));
}

#[test]
fn an_osc_sequence_the_engine_does_not_know_goes_to_the_panel() {
    let (mut session, _) = started_session(Modes::default(), OnExit::Ask);
    session.wake(b"\x1b]7577;pid=1\x07", None, true);
    assert_eq!(session.take_requests(), [Request::UnknownSequence(b"7577;pid=1".to_vec())]);
    session.wake(b"text", None, true);
    assert!(session.take_requests().is_empty());
}
