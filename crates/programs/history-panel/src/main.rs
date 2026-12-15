//! History panel: the branches, the commits and the graph of a repository.
//! What it does is in `history-core`; here are the pieces that read the
//! repository and place the graph, each chosen in `[history]` of the
//! configuration, the threads and the clock.
//!
//! `telier-history [folder]`: the repository of `folder`, or of the one it
//! starts in.

mod git;
mod pieces;
mod renderdag;
mod worker;

use history_core::actions::Effect;
use history_core::ports::Clock;
use history_core::screen::Screen;
use panel_protocol::{Clipboard, Copied, OpenAt, Spot, TextArea, ToHost};
use panel_toolkit::{Bus, DrawContext, KeyInput, MouseInput, PanelApp, Waker};
use pixel_canvas::Canvas;
use settings::pieces::choose;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use worker::{Mailbox, ThreadWorker};

/// How often it is looked whether something is due.
const TICK: Duration = Duration::from_millis(250);

#[derive(Clone, Copy)]
struct SystemClock(Instant);

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

struct HistoryPanel {
    folder: PathBuf,
    settings: settings::History,
    clock: SystemClock,
    /// Once started.
    running: Option<(Screen, Mailbox)>,
}

impl HistoryPanel {
    /// Does something, and then what it asked for.
    fn change(&mut self, bus: &mut Bus, change: impl FnOnce(&mut Screen) -> bool) -> bool {
        let Some((screen, _)) = &mut self.running else { return false };
        let is_different = change(screen);
        for effect in screen.take_effects() {
            match effect {
                Effect::Show(commit) => bus.ask(&ToHost::Open {
                    kind: "diff".into(),
                    arguments: commit.map_or_else(Vec::new, |id| vec!["--commit".into(), id.0.to_string()]),
                    at: Some(OpenAt::Spot(Spot::Modal)),
                    name: None,
                    working_folder: self.folder.to_str().map(String::from),
                }),
                Effect::Copy(text) => {
                    bus.ask(&ToHost::ClipboardSet { content: Copied::Text { text }, which: Clipboard::Clipboard })
                }
                // The screen's own.
                Effect::Search | Effect::ClearFilter => {}
            }
        }
        is_different
    }
}

impl PanelApp for HistoryPanel {
    fn start(&mut self, waker: Waker) {
        let ring = waker.clone();
        let mailbox = Mailbox::new(move || ring.wake());
        let (_, open_source, why) = choose("history source", pieces::SOURCES, self.settings.source.as_deref());
        why.into_iter().for_each(|why| eprintln!("history: {why}"));
        let (_, open_lanes, why) = choose("history lanes", pieces::LANES, self.settings.lanes.as_deref());
        why.into_iter().for_each(|why| eprintln!("history: {why}"));
        let worker = ThreadWorker::new(open_source(self.folder.clone()), mailbox.clone());
        let screen = Screen::new(Box::new(worker), open_lanes(), Box::new(self.clock));
        self.running = Some((screen, mailbox));
        std::thread::spawn(move || loop {
            std::thread::sleep(TICK);
            waker.wake();
        });
    }

    fn wake(&mut self) -> bool {
        let Some((screen, mailbox)) = &mut self.running else { return false };
        screen.tick();
        screen.handle(mailbox.take())
    }

    fn focus(&mut self, focused: bool) {
        if let Some((screen, _)) = self.running.as_mut().filter(|_| focused) {
            screen.focus();
        }
    }

    fn key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        self.change(bus, |screen| screen.key(key))
    }

    fn scroll(&mut self, lines: i32) -> bool {
        self.running.as_mut().is_some_and(|(screen, _)| screen.scroll(lines))
    }

    fn mouse(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        let now = self.clock.now();
        self.change(bus, |screen| screen.mouse(mouse, now))
    }

    fn text_area(&self) -> Option<TextArea> {
        self.running.as_ref().and_then(|(screen, _)| screen.text_area())
    }

    fn title(&self) -> Option<String> {
        let name = self.folder.file_name().unwrap_or(self.folder.as_os_str()).to_string_lossy().into_owned();
        let references = self.running.as_ref().map_or(&[][..], |(screen, _)| screen.session().references());
        let current = references.iter().find(|reference| reference.is_current);
        Some(current.map_or(name.clone(), |current| format!("{name} · {}", current.label)))
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        if let Some((screen, _)) = &mut self.running {
            screen.paint(canvas, context.font, context.scale, context.focused, context.palette);
        }
    }
}

fn main() -> anyhow::Result<()> {
    let given = std::env::args_os().nth(1).map_or_else(|| PathBuf::from("."), PathBuf::from);
    // `.` at the end is not a name.
    let folder: PathBuf = std::path::absolute(given)?.components().collect();
    let settings = settings::Config::load().history;
    panel_toolkit::run(&mut HistoryPanel { folder, settings, clock: SystemClock(Instant::now()), running: None })
}
