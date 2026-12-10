//! Tree panel: the folders and files of the folder it starts in, or of the
//! one given, kept up with the disk. Arrows, PageUp/PageDown and Home/End to
//! move, unfold and fold; a file opens in the pane that shows it, or is
//! dragged to one ([`sending`]).

mod sending;

use file_icons::Icons;
use files_core::ports::{Clock, Ports};
use files_core::session::Session;
use files_core::view::View;
use folder_watching::clock::{Alarm, SystemClock};
use folder_watching::lanes::ThreadLanes;
use folder_watching::mailbox::Mailbox;
use panel_protocol::ToHost;
use panel_toolkit::{Bus, DrawContext, KeyInput, MouseAction, MouseInput, PanelApp, Waker};
use pixel_canvas::Canvas;
use sending::Sending;
use std::path::PathBuf;

struct TreePanel {
    root: PathBuf,
    clock: SystemClock,
    /// Once started.
    running: Option<Running>,
    sending: Sending,
    /// Until started.
    icons: Option<Box<dyn Icons>>,
}

struct Running {
    view: View,
    mailbox: Mailbox,
    alarm: Alarm,
    waker: Waker,
}

impl TreePanel {
    /// Does something with the tree, sends what it opened or started to
    /// drag, and sets the alarm to what is due then.
    fn change(&mut self, change: impl FnOnce(&mut View, &Mailbox) -> bool) -> bool {
        let Some(running) = &mut self.running else { return false };
        let is_different = change(&mut running.view, &running.mailbox);
        running.view.tick(self.clock.now());
        if let Some(opening) = running.view.take_opening() {
            self.sending.open(opening, running.waker.clone());
        }
        if let Some(path) = running.view.take_dragged() {
            self.sending.drag(path, running.waker.clone());
        }
        running.alarm.set(running.view.next_due());
        is_different
    }
}

impl PanelApp for TreePanel {
    fn start(&mut self, waker: Waker) {
        let ring = waker.clone();
        let mailbox = Mailbox::new(move || ring.wake());
        let alarm = Alarm::new(self.clock, {
            let waker = waker.clone();
            move || waker.wake()
        });
        let ports = Ports { lanes: Box::new(ThreadLanes::new(mailbox.clone())), clock: Box::new(self.clock) };
        let view = View::new(Session::new(self.root.clone(), ports), self.icons.take());
        self.running = Some(Running { view, mailbox, alarm, waker });
        self.change(|_, _| true);
    }

    fn wake(&mut self) -> bool {
        self.change(|view, mailbox| view.handle(mailbox.take()))
    }

    fn focus(&mut self, focused: bool) {
        self.change(|view, _| {
            if focused {
                view.focus();
            }
            true
        });
    }

    fn key(&mut self, key: &KeyInput, _bus: &mut Bus) -> bool {
        self.change(|view, _| view.key(key))
    }

    fn scroll(&mut self, lines: i32) -> bool {
        self.change(|view, _| view.scroll(lines))
    }

    fn mouse(&mut self, mouse: &MouseInput, _bus: &mut Bus) -> bool {
        let now = self.clock.now();
        if mouse.action != MouseAction::Move {
            self.sending.forget_dragged();
        }
        self.change(|view, _| view.mouse(mouse, now))
    }

    fn requests(&mut self) -> Vec<ToHost> {
        self.sending.requests()
    }

    fn drag_ended(&mut self, drag: u64, target: Option<&str>) -> bool {
        self.sending.drag_ended(drag, target);
        false
    }

    fn title(&self) -> Option<String> {
        let name = self.root.file_name().unwrap_or(self.root.as_os_str());
        Some(name.to_string_lossy().into_owned())
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        if let Some(running) = &mut self.running {
            running.view.paint(canvas, context.font, context.scale, context.focused, (context.theme, context.palette));
        }
    }
}

fn main() -> anyhow::Result<()> {
    let given = std::env::args_os().nth(1).map_or_else(|| PathBuf::from("."), PathBuf::from);
    // Not resolved further: the folder may hang, and only a lane may wait
    // for it.
    let root = std::path::absolute(given)?;
    let icons = icon_packs::open(settings::Config::load().icons.pack.as_deref());
    let (clock, sending) = (SystemClock::new(), Sending::default());
    panel_toolkit::run(&mut TreePanel { root, clock, running: None, sending, icons })
}
