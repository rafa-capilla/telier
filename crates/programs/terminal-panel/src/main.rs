//! Terminal panel: your shell, or the program given with `-e`, in a PTY,
//! emulated by a terminal engine and drawn cell by cell into the panel's
//! buffer, with more shells in tabs ([`tabs`]). Each terminal is a
//! [`Session`] of the core; this program gives it its adapters: the pieces
//! that can be swapped ([`settings::pieces`]), each chosen in `[terminal]` of
//! the configuration (the engine, the keyboard, the mouse and the type), the
//! program's PTY ([`pty`]), what it runs ([`command`]), how it comes back
//! when the pane opens again ([`resuming`]) and the clock ([`ticker`]).

mod command;
mod cosmic;
mod ghostty;
mod pieces;
mod pty;
mod resuming;
mod shell;
mod tabs;
mod ticker;

use color_theme::DARK;
use command::Program;
use panel_protocol::ToHost;
use panel_toolkit::{Bus, Clipboard, DrawContext, KeyInput, Loss, MouseInput, PanelApp, Waker};
use pieces::{ENGINES, GLYPHS, KEYS, MICE};
use pixel_canvas::Canvas;
use program_resume::Resumer;
use resuming::Kept;
use settings::{Config, Terminal};
use std::path::{Path, PathBuf};

const PLAIN_TEXT: &str = "text/plain";
use tabs::{Held, Tab};
use terminal_core::engine::Geometry;
use terminal_core::keys;
use terminal_core::mouse::{Mouse, MouseEvent};
use terminal_core::session::{Frame, OnExit, Options, Pieces, Session};
use ticker::Ticker;
use web_toolbar::tab_bar::{TabBar, TabPart};

/// The font size when the configuration says none, in pixels at scale 1.
const FONT_SIZE: f32 = 14.0;

/// The panel before [`PanelApp::start`], and its tabs after.
struct TerminalPanel {
    config: Terminal,
    /// What runs first, and what happens when it ends.
    first: (Program, OnExit),
    /// The tabs kept the last time, until they open.
    kept: Option<Kept>,
    tabs: Vec<Tab>,
    /// The tab in front.
    front: usize,
    tab_bar: TabBar,
    /// The panel's width, height and scale.
    slot: (u32, u32, f32),
    /// Where the pointer was pressed, until it is released.
    held: Option<Held>,
    hovered: Option<TabPart>,
    /// Whether the pointer is over the tabs.
    over_tabs: bool,
    focused: bool,
    waker: Option<Waker>,
    /// Wakes the panel while a program that said how it comes back has
    /// ended and is not forgotten yet.
    ticker: Option<Ticker>,
    closing: bool,
    /// What the tabs ask of the host, until it is sent.
    to_host: Vec<ToHost>,
    /// The tab whose closing the host was asked about.
    asked_close: Option<usize>,
}

impl TerminalPanel {
    /// A session running `program` in `folder` (the panel's if none), with
    /// the pieces of the configuration.
    fn open_tab(&self, program: &Program, on_exit: OnExit, folder: Option<PathBuf>) -> Result<Tab, String> {
        let waker = self.waker.clone().ok_or("the panel has not started")?;
        let config = &self.config;
        let writer = pty::writer();
        let (shell, output, resumer) = resuming::launch(waker.clone(), program, &writer, folder);
        let (name, open, why) = settings::pieces::choose("terminal engine", ENGINES, config.engine.as_deref());
        if let Some(why) = why {
            eprintln!("telier-terminal: {why}");
        }
        let engine = open(80, 24, DARK.foreground, DARK.background, shell.reply())
            .map_err(|error| format!("cannot start the {name} terminal engine: {error}"))?;
        let keys = open_piece("terminal keys", KEYS, config.keys.as_deref(), |open| open(), || Box::new(keys::Basic));
        let mouse = open_piece("terminal mouse", MICE, config.mouse.as_deref(), |open| open(), || Box::new(NoMouse));
        let family = config.font.clone().unwrap_or_else(|| "monospace".into());
        let glyphs = open_piece(
            "terminal glyphs",
            GLYPHS,
            config.glyphs.as_deref(),
            |open| open(&family),
            || panic!("no type can draw the terminal"),
        );
        let options = Options {
            font_size: config.font_size.unwrap_or(FONT_SIZE),
            ligatures: config.ligatures.unwrap_or(true),
            on_exit,
        };
        let pieces = Pieces { engine, keys, mouse, glyphs };
        let session = Session::new(pieces, Box::new(shell), Box::new(Ticker::start(waker)), options, &DARK);
        Ok(Tab { session, output, shown: program.shown(), writer, shape: "", resumer })
    }

    /// The tabs kept the last time, or the first program.
    fn open_first_tabs(&mut self) {
        let kept = self.kept.take().unwrap_or_default();
        let user = program_resume::current_user();
        let mut programs = resuming::reopened(&kept, &self.first.0, user, Path::is_dir);
        if programs.is_empty() {
            programs.push((self.first.0.clone(), None));
        }
        for (index, (program, folder)) in programs.into_iter().enumerate() {
            let on_exit = if index == 0 { self.first.1 } else { OnExit::Ask };
            match self.open_tab(&program, on_exit, folder) {
                Ok(tab) => self.tabs.push(tab),
                Err(error) if index == 0 => panic!("{error}"),
                Err(error) => eprintln!("telier-terminal: {error}"),
            }
        }
        self.front = kept.front.min(self.tabs.len() - 1);
        self.tabs[self.front].session.focus(self.focused);
    }
}

impl PanelApp for TerminalPanel {
    /// The tabs open with the first size, after what was kept arrives.
    fn start(&mut self, waker: Waker) {
        self.ticker = Some(Ticker::start(waker.clone()));
        self.waker = Some(waker);
    }

    fn restore(&mut self, state: &str) {
        self.kept = resuming::kept(state);
    }

    fn state(&mut self) -> Option<String> {
        let resumes = self.tabs.iter().map(|tab| tab.resumer.as_ref().and_then(|resumer| resumer.resume().cloned()));
        resuming::state(resumes.collect(), self.front)
    }

    fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.slot = (width, height, scale);
        if self.tabs.is_empty() {
            self.open_first_tabs();
        }
        self.lay_out();
    }

    fn requests(&mut self) -> Vec<ToHost> {
        std::mem::take(&mut self.to_host)
    }

    fn gives(&self) -> Vec<&'static str> {
        vec![PLAIN_TEXT]
    }

    /// The screen of the tab in front, as it shows.
    fn give(&mut self, media_type: &str) -> Option<Vec<u8>> {
        let tab = self.tabs.get(self.front).filter(|_| media_type == PLAIN_TEXT)?;
        Some(tab.session.screen_text().into_bytes())
    }

    fn title(&self) -> Option<String> {
        self.tabs.get(self.front).map(Tab::label)
    }

    /// The commands running in the shells of its tabs.
    fn losing(&self) -> Vec<Loss> {
        self.tabs.iter().filter_map(Tab::loss).collect()
    }

    fn answered(&mut self, tag: &str) -> bool {
        TerminalPanel::answered(self, tag)
    }

    fn wake(&mut self) -> bool {
        let mut index = 0;
        let alone = self.tabs.len() == 1;
        while let Some(tab) = self.tabs.get_mut(index) {
            let (bytes, ended) = tab.output.take();
            tab.session.wake(&bytes, ended, alone);
            if let Some(resumer) = tab.resumer.as_mut() {
                resumer.forget_ended();
            }
            self.follow_requests(index);
            index += 1;
        }
        let ending = self.tabs.iter().any(|tab| tab.resumer.as_ref().is_some_and(Resumer::ending));
        if let Some(ticker) = &self.ticker {
            ticker.ended(ending);
        }
        self.follow_exits();
        true
    }

    fn done(&self) -> bool {
        self.closing
    }

    fn scroll(&mut self, lines: i32) -> bool {
        self.tabs.get_mut(self.front).is_some_and(|tab| tab.session.scroll(lines))
    }

    fn mouse(&mut self, mouse: &MouseInput, _bus: &mut Bus) -> bool {
        self.pointer(mouse)
    }

    fn key(&mut self, key: &KeyInput, _bus: &mut Bus) -> bool {
        self.with_front(|session| session.key(key))
    }

    fn clipboard(&mut self, text: &str, _which: Clipboard, _bus: &mut Bus) -> bool {
        self.with_front(|session| session.paste(text))
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if let Some(tab) = self.tabs.get_mut(self.front) {
            tab.session.focus(focused);
        }
    }

    fn pointer_shape(&self) -> Option<String> {
        let shape = if self.over_tabs { "default" } else { self.tabs.get(self.front)?.shape };
        Some(shape).filter(|shape| !shape.is_empty()).map(str::to_string)
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let Some(tab) = self.tabs.get_mut(self.front) else {
            canvas.fill(context.palette.background);
            return;
        };
        let frame =
            Frame { palette: context.palette, font: context.font, scale: context.scale, focused: context.focused };
        let top = self.tab_bar.height().max(0) as u32;
        let start = ((top * canvas.width) as usize).min(canvas.pixels.len());
        let mut below = Canvas {
            pixels: &mut canvas.pixels[start..],
            width: canvas.width,
            height: canvas.height.saturating_sub(top),
        };
        tab.session.draw(&mut below, &frame);
        let labels: Vec<String> = self.tabs.iter().map(Tab::label).collect();
        self.tab_bar.draw(canvas, context, &labels, self.hovered);
    }
}

/// A mouse for when none can start: the program gets no pointer.
struct NoMouse;

impl Mouse for NoMouse {
    fn encode(&mut self, _: &MouseEvent, _: &terminal_core::engine::Modes, _: &Geometry) -> Vec<u8> {
        Vec::new()
    }
}

/// Opens the piece asked for of a kind, or the next ones that open, or the
/// fallback.
fn open_piece<O, T: ?Sized>(
    kind: &str,
    list: &[(&str, O)],
    wanted: Option<&str>,
    open: impl Fn(&O) -> Result<Box<T>, String>,
    fallback: impl FnOnce() -> Box<T>,
) -> Box<T> {
    let (name, _, why) = settings::pieces::choose(kind, list, wanted);
    if let Some(why) = why {
        eprintln!("telier-terminal: {why}");
    }
    let first = list.iter().position(|(piece_name, _)| *piece_name == name).unwrap_or(0);
    for (piece_name, piece_opener) in list[first..].iter().chain(&list[..first]) {
        match open(piece_opener) {
            Ok(piece) => return piece,
            Err(error) => eprintln!("telier-terminal: the {piece_name} {kind} cannot start: {error}"),
        }
    }
    fallback()
}

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let first = command::parse(&arguments).map_err(anyhow::Error::msg)?;
    panel_toolkit::run(&mut TerminalPanel {
        config: Config::load().terminal,
        first,
        kept: None,
        tabs: Vec::new(),
        front: 0,
        tab_bar: TabBar::default(),
        slot: (1, 1, 1.0),
        held: None,
        hovered: None,
        over_tabs: false,
        focused: false,
        waker: None,
        ticker: None,
        closing: false,
        to_host: Vec::new(),
        asked_close: None,
    })
}
