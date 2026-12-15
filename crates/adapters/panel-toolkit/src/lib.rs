//! Panel startup: connects to the host, receives its slot and its buffer,
//! draws and reports each frame.

use anyhow::{Context, Result};
use base64::prelude::{Engine, BASE64_STANDARD};
pub use color_theme::{Palette, Theme};
use local_sockets::Connection;
use memmap2::MmapMut;
pub use panel_protocol::{
    ChoiceKind, Clipboard, Edge, IconLines, KeyInput, Loss, MouseAction, MouseButton, MouseInput, OpenChoice,
    PanePreview, SavedChoice, SavedWorkspace, ScrollInput, SettingsChange, TextArea, WindowSettings, WorkspacePreview,
};
use panel_protocol::{Copied, ToHost, ToPanel};
use pixel_canvas::Canvas;
use pixel_canvas::Typeface;
pub use pixel_canvas::{ScrollBar, ScrollBarPointer};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::sync::mpsc::{channel, Sender};

pub struct DrawContext<'a> {
    pub font: &'a dyn Typeface,
    pub scale: f32,
    pub focused: bool,
    pub theme: Theme,
    /// The colours to paint with: those of `theme`, with the user's.
    pub palette: &'a Palette,
}

pub struct Bus {
    stream: Connection,
}

impl Bus {
    pub fn publish(&mut self, topic: &str, data: Value) {
        let _ = panel_protocol::send(&mut self.stream, &ToHost::Publish { topic: topic.to_string(), data });
    }

    /// Asks the host for something (open a pane, a project…), without
    /// waiting for its answer.
    pub fn ask(&mut self, message: &ToHost) {
        let _ = panel_protocol::send(&mut self.stream, message);
    }
}

enum Event {
    Host(Box<ToPanel>),
    Wake,
    Closed,
}

/// Lets a panel wake its loop from another thread (e.g. when PTY output
/// arrives).
#[derive(Clone)]
pub struct Waker(Sender<Event>);

impl Waker {
    pub fn wake(&self) {
        let _ = self.0.send(Event::Wake);
    }
}

/// What puts `bytes` of `media_type` (`image/png`…) on the clipboard, for
/// other programs to paste.
pub fn copying(media_type: &str, bytes: &[u8]) -> ToHost {
    ToHost::ClipboardSet { content: in_base64(media_type, bytes), which: Clipboard::Clipboard }
}

/// `bytes` of `media_type` as they go to the host.
fn in_base64(media_type: &str, bytes: &[u8]) -> Copied {
    Copied::Bytes { media_type: media_type.to_string(), data: BASE64_STANDARD.encode(bytes) }
}

/// A file a panel shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Showing {
    pub path: String,
    pub media_type: Option<String>,
}

pub trait PanelApp {
    fn subscriptions(&self) -> Vec<&'static str> {
        vec![]
    }
    /// Media ranges this panel accepts as content, through [`PanelApp::deliver`].
    fn accepts(&self) -> Vec<&'static str> {
        vec![]
    }
    /// Media types this panel gives what it shows in, through
    /// [`PanelApp::give`]: for whoever reads the pane.
    fn gives(&self) -> Vec<&'static str> {
        vec![]
    }
    /// What the panel shows, as bytes of `media_type`, one of
    /// [`PanelApp::gives`]; none if there is nothing to give.
    fn give(&mut self, _media_type: &str) -> Option<Vec<u8>> {
        None
    }
    /// Does `operation`, one that its kind declares in `panels/<kind>.toml`,
    /// with `input`, its arguments: its result, an object, and whether a
    /// redraw is needed; or why it was not done.
    fn operate(&mut self, operation: &str, _input: &Value) -> Result<(Map<String, Value>, bool), String> {
        Err(format!("this pane does not do {operation}"))
    }
    /// Whether the panel wants the window's settings, through
    /// [`PanelApp::settings`].
    fn watches_settings(&self) -> bool {
        false
    }
    /// The window's settings, at the start and whenever they change.
    /// Returns true if a redraw is needed.
    fn settings(&mut self, _settings: &WindowSettings) -> bool {
        false
    }
    /// Whether the panel wants what there is to open, through
    /// [`PanelApp::choices`].
    fn wants_choices(&self) -> bool {
        false
    }
    /// What there is to open, and the drawings of the kinds of panel. Returns true if a redraw is needed.
    fn choices(&mut self, _choices: Vec<SavedChoice>, _icons: BTreeMap<String, IconLines>) -> bool {
        false
    }
    /// The folder that the panel asked to open as a project opens, or why it
    /// cannot. Returns true if a redraw is needed.
    fn folder_taken(&mut self, _error: Option<String>) -> bool {
        false
    }
    /// What the panel asked to delete is deleted, or why it cannot be.
    /// Returns true if a redraw is needed.
    fn choice_deleted(&mut self, _error: Option<String>) -> bool {
        false
    }
    /// What the panel asked to move is moved, or why it cannot be. Returns
    /// true if a redraw is needed.
    fn choice_moved(&mut self, _error: Option<String>) -> bool {
        false
    }
    fn start(&mut self, _waker: Waker) {}
    fn resize(&mut self, _w: u32, _h: u32, _scale: f32) {}
    /// Returns true if a redraw is needed.
    fn key(&mut self, _key: &KeyInput, _bus: &mut Bus) -> bool {
        false
    }
    /// The mouse wheel: `lines` to scroll, down when positive. Returns true
    /// if a redraw is needed.
    fn scroll(&mut self, _lines: i32) -> bool {
        false
    }
    /// The wheel with all that is known of it, also what does not reach a
    /// line. A panel that moves by lines only needs [`PanelApp::scroll`].
    fn wheel(&mut self, wheel: &ScrollInput) -> bool {
        wheel.lines != 0 && self.scroll(wheel.lines)
    }
    /// What an input method is composing; empty, nothing. Returns true if a
    /// redraw is needed.
    fn compose(&mut self, _text: &str, _caret: usize) -> bool {
        false
    }
    /// What an input method wrote, as a key if the panel does not care.
    fn commit(&mut self, text: &str, bus: &mut Bus) -> bool {
        self.key(&KeyInput { text: Some(text.to_string()), ..KeyInput::default() }, bus)
    }
    /// Where text is written, if it is and input methods can be used there.
    /// Checked and sent like the title.
    fn text_area(&self) -> Option<TextArea> {
        None
    }
    /// The pane gains or loses the focus (it is redrawn after).
    fn focus(&mut self, _focused: bool) {}
    /// The pointer over the panel: moving, or a button. Returns true if a
    /// redraw is needed.
    fn mouse(&mut self, _m: &MouseInput, _bus: &mut Bus) -> bool {
        false
    }
    /// The text of a clipboard, as asked with `clipboard.get`. Returns true
    /// if a redraw is needed.
    fn clipboard(&mut self, _text: &str, _which: Clipboard, _bus: &mut Bus) -> bool {
        false
    }
    /// Bytes of `media_type` from a clipboard, as asked with `types` in
    /// `clipboard.get`. Returns true if a redraw is needed.
    fn pasted(&mut self, _media_type: &str, _bytes: &[u8]) -> bool {
        false
    }
    fn message(&mut self, _topic: &str, _data: &Value, _from: &str) -> bool {
        false
    }
    fn wake(&mut self) -> bool {
        false
    }
    /// The host delivers a file to the panel, to show in a new tab if the
    /// panel has tabs and `new_tab`. Returns true if a redraw is needed.
    fn deliver(&mut self, _path: &str, _media_type: Option<&str>, _new_tab: bool) -> bool {
        false
    }
    /// What the panel dragged (`drag.start`) was let go on the pane with this
    /// address, which takes it, or nowhere. Returns true if a redraw is
    /// needed.
    fn drag_ended(&mut self, _drag: u64, _target: Option<&str>) -> bool {
        false
    }
    /// What the panel asks of the host when no event with a [`Bus`] brought
    /// it. Taken after each batch of events.
    fn requests(&mut self) -> Vec<ToHost> {
        vec![]
    }
    /// What the panel had open the last time, as [`PanelApp::state`] said,
    /// if it had something: before its first size and anything delivered.
    fn restore(&mut self, _state: &str) {}
    /// What the panel has open, in a text only it understands, to get it
    /// back in [`PanelApp::restore`]. Checked and sent like the title;
    /// `None`, nothing to keep.
    fn state(&mut self) -> Option<String> {
        None
    }
    /// What the panel shows, for the host's bar above it (a file name, the
    /// title a program set…). Checked after each batch of events and sent
    /// when it changes; `None` leaves the host's own.
    fn title(&self) -> Option<String> {
        None
    }
    /// The file the panel shows, as an absolute path, and its media type
    /// if it knows: the host offers to open it with other programs.
    /// Checked and sent like the title.
    fn showing(&self) -> Option<Showing> {
        None
    }
    /// A control of the pane's bar was pressed (`[[controls]]` in the
    /// description of its kind). Returns true if a redraw is needed.
    fn control(&mut self, _name: &str) -> bool {
        false
    }
    /// The user closes anyway what the panel asked about with `tag`
    /// ([`ToHost::AskClosing`]). Returns true if a redraw is needed.
    fn answered(&mut self, _tag: &str) -> bool {
        false
    }
    /// The controls of the pane's bar that are on, by their names, for the
    /// host to light them. Checked and sent like the title.
    fn controls_on(&self) -> Vec<String> {
        Vec::new()
    }
    /// What closing the pane would lose (changes not written, programs
    /// running): the host asks before. Checked and sent like the title.
    fn losing(&self) -> Vec<Loss> {
        Vec::new()
    }
    /// The shape of the pointer over the panel, by its CSS name. Checked and
    /// sent like the title, so that it can change without the pointer
    /// moving; `None` leaves it as it was.
    fn pointer_shape(&self) -> Option<String> {
        None
    }
    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext);
    /// If it returns true, the panel exits and the host closes its slot.
    fn done(&self) -> bool {
        false
    }
}

pub fn run(app: &mut impl PanelApp) -> Result<()> {
    let socket = std::env::var("TELIER_SOCKET").context("TELIER_SOCKET is missing: panels are launched by the host")?;
    let pane = std::env::var("TELIER_PANE").context("TELIER_PANE is missing")?;
    let stream = Connection::connect(&socket)?;
    let mut bus = Bus { stream: stream.try_clone()? };
    let accepts = app.accepts().into_iter().map(String::from).collect();
    let gives = app.gives().into_iter().map(String::from).collect();
    let hello = ToHost::Hello { pane, accepts, gives, version: panel_protocol::VERSION };
    panel_protocol::send(&mut bus.stream, &hello)?;
    for topic in app.subscriptions() {
        panel_protocol::send(&mut bus.stream, &ToHost::Subscribe { topic: topic.to_string() })?;
    }
    if app.watches_settings() {
        panel_protocol::send(&mut bus.stream, &ToHost::SettingsWatch {})?;
    }
    if app.wants_choices() {
        panel_protocol::send(&mut bus.stream, &ToHost::ChoicesGet {})?;
    }

    let (sender, receiver) = channel();
    let reader_sender = sender.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            match panel_protocol::decode::<ToPanel>(&line) {
                Ok(message) => {
                    if reader_sender.send(Event::Host(Box::new(message.message))).is_err() {
                        return;
                    }
                }
                Err(error) => eprintln!("panel: ignoring a message from the host: {error}"),
            }
        }
        let _ = reader_sender.send(Event::Closed);
    });
    app.start(Waker(sender));

    let font = system_fonts::typeface_matching("sans-serif").expect("no usable font was found");
    let (mut frame_width, mut frame_height, mut scale, mut focused) = (0u32, 0u32, 1.0f32, false);
    let mut theme = Theme::default();
    let mut palette = *theme.palette();
    let mut map: Option<MmapMut> = None;
    let mut map_path = String::new();
    let mut title: Option<String> = None;
    let mut showing: Option<Showing> = None;
    let mut controls_on: Vec<String> = Vec::new();
    let mut losses = Vec::new();
    let mut pointer_shape: Option<String> = None;
    let mut text_area: Option<TextArea> = None;
    // What the host keeps, once it said it.
    let mut kept_state: Option<Option<String>> = None;
    // Like Wayland's frame callback: no new frame is drawn until the host
    // confirms it has copied the previous one.
    let (mut dirty, mut can_draw) = (false, true);

    loop {
        // Handle everything pending before drawing once.
        let mut events = vec![receiver.recv()?];
        events.extend(receiver.try_iter());
        for event in events {
            let message = match event {
                Event::Closed => return Ok(()),
                Event::Wake => {
                    dirty |= app.wake();
                    continue;
                }
                Event::Host(message) => *message,
            };
            dirty |= match message {
                ToPanel::Configure {
                    width,
                    height,
                    scale: new_scale,
                    buffer,
                    theme: new_theme,
                    palette: new_palette,
                } => {
                    (frame_width, frame_height, scale, theme) = (width, height, new_scale as f32, new_theme);
                    palette = new_palette.unwrap_or(*new_theme.palette());
                    let need = (frame_width as usize) * (frame_height as usize) * 4;
                    if buffer != map_path || map.as_ref().is_none_or(|mapped| mapped.len() < need) {
                        let file = std::fs::OpenOptions::new().read(true).write(true).open(&buffer)?;
                        // SAFETY: the host creates the buffer and only reads it
                        // between our pane.frame and its pane.frame_done.
                        map = Some(unsafe { MmapMut::map_mut(&file)? });
                        map_path = buffer;
                    }
                    app.resize(frame_width, frame_height, scale);
                    true
                }
                ToPanel::Focus { focused: is_focused } => {
                    focused = is_focused;
                    app.focus(is_focused);
                    true
                }
                ToPanel::FrameDone {} => {
                    can_draw = true;
                    false
                }
                ToPanel::Key(key) => app.key(&key, &mut bus),
                ToPanel::Scroll(wheel) => app.wheel(&wheel),
                ToPanel::Compose { text, caret } => app.compose(&text, caret),
                ToPanel::Commit { text } => app.commit(&text, &mut bus),
                ToPanel::Mouse(mouse) => app.mouse(&mouse, &mut bus),
                ToPanel::Message { topic, data, from } => app.message(&topic, &data, &from),
                ToPanel::Control { name } => app.control(&name),
                ToPanel::Answered { tag } => app.answered(&tag),
                ToPanel::Give { request, media_type } => {
                    let given = app.gives().contains(&media_type.as_str()).then(|| app.give(&media_type)).flatten();
                    let content = given.map(|bytes| in_base64(&media_type, &bytes));
                    panel_protocol::send(&mut bus.stream, &ToHost::Given { request, content })?;
                    false
                }
                ToPanel::Operate { request, operation, input } => {
                    let (reply, redraw) = match app.operate(&operation, &input) {
                        Ok((result, redraw)) => {
                            (ToHost::Operated { request, result: Some(result), error: None }, redraw)
                        }
                        Err(error) => (ToHost::Operated { request, result: None, error: Some(error) }, false),
                    };
                    panel_protocol::send(&mut bus.stream, &reply)?;
                    redraw
                }
                ToPanel::Deliver { path, media_type, new_tab } => app.deliver(&path, media_type.as_deref(), new_tab),
                ToPanel::DragEnd { drag, target } => app.drag_ended(drag, target.as_deref()),
                ToPanel::Clipboard { content: Copied::Text { text }, which } => app.clipboard(&text, which, &mut bus),
                ToPanel::Clipboard { content: Copied::Bytes { media_type, data }, .. } => {
                    match BASE64_STANDARD.decode(data) {
                        Ok(bytes) => app.pasted(&media_type, &bytes),
                        Err(error) => {
                            eprintln!("panel: the pasted {media_type} is not base64: {error}");
                            false
                        }
                    }
                }
                ToPanel::Restore { state } => {
                    if let Some(state) = &state {
                        app.restore(state);
                    }
                    kept_state = Some(state);
                    true
                }
                ToPanel::Choices { choices, icons } => app.choices(choices, icons),
                ToPanel::ChoiceMoved { error } => app.choice_moved(error),
                ToPanel::ChoiceDeleted { error } => app.choice_deleted(error),
                ToPanel::FolderTaken { error } => app.folder_taken(error),
                ToPanel::Settings(settings) => app.settings(&settings),
            };
        }
        if app.done() {
            return Ok(());
        }
        for request in app.requests() {
            panel_protocol::send(&mut bus.stream, &request)?;
        }
        let now = app.title();
        if now.is_some() && now != title {
            panel_protocol::send(&mut bus.stream, &ToHost::Title { title: now.clone().unwrap_or_default() })?;
            title = now;
        }
        let now = app.losing();
        if now != losses {
            panel_protocol::send(&mut bus.stream, &ToHost::Losing { losses: now.clone() })?;
            losses = now;
        }
        let now = app.controls_on();
        if now != controls_on {
            panel_protocol::send(&mut bus.stream, &ToHost::Controls { on: now.clone() })?;
            controls_on = now;
        }
        let now = app.showing();
        if now != showing {
            let (path, media_type) = now.clone().map_or((None, None), |shown| (Some(shown.path), shown.media_type));
            panel_protocol::send(&mut bus.stream, &ToHost::Showing { path, media_type })?;
            showing = now;
        }
        if let Some(kept) = &mut kept_state {
            let now = app.state();
            if now != *kept {
                panel_protocol::send(&mut bus.stream, &ToHost::State { state: now.clone() })?;
                *kept = now;
            }
        }
        let now = app.pointer_shape();
        if let Some(shape) = now.filter(|shape| pointer_shape.as_ref() != Some(shape)) {
            panel_protocol::send(&mut bus.stream, &ToHost::Pointer { shape: shape.clone() })?;
            pointer_shape = Some(shape);
        }

        let now = app.text_area();
        if now != text_area {
            panel_protocol::send(&mut bus.stream, &ToHost::TextInput { area: now })?;
            text_area = now;
        }

        if let (true, true, Some(mapped)) = (dirty, can_draw, map.as_mut()) {
            let pixel_count = (frame_width * frame_height) as usize;
            if frame_width == 0 || frame_height == 0 || pixel_count * 4 > mapped.len() {
                continue;
            }
            dirty = false;
            can_draw = false;
            // SAFETY: the mapping holds at least w×h u32s, page-aligned, and
            // the host does not read it until our pane.frame.
            let pixels = unsafe { std::slice::from_raw_parts_mut(mapped.as_mut_ptr() as *mut u32, pixel_count) };
            let mut canvas = Canvas { pixels, width: frame_width, height: frame_height };
            app.draw(&mut canvas, &DrawContext { font: font.as_ref(), scale, focused, theme, palette: &palette });
            panel_protocol::send(&mut bus.stream, &ToHost::Frame { width: frame_width, height: frame_height })?;
        }
    }
}
