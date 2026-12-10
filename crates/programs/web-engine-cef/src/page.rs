//! A page: its browser of CEF, what its pane orders, and what it tells it.

use crate::input::{button_flag, flags, key_events};
use crate::panes::Panes;
use crate::picture::{Picture, Shared};
use crate::tasks;
use crate::tools::Tie;
use cef::*;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_engine_protocol::{Action, Button, Edit, FromEngine, Mouse, PageId, ToEngine};

/// What ends what is being composed comes just after saying that nothing is.
const BEFORE_LEAVING: Duration = Duration::from_millis(20);
const BEFORE_COPYING: Duration = Duration::from_millis(30);

/// What a pane hears.
pub type Teller = Arc<dyn Fn(&FromEngine) + Send + Sync>;

/// Only used in the thread of CEF's interface, except while it is made.
pub struct Page {
    pub id: PageId,
    pub pane: u64,
    pub panes: Panes,
    tell: Teller,
    state: Mutex<State>,
}

struct State {
    browser: Option<Browser>,
    width: u32,
    height: u32,
    scale: f64,
    picture: Picture,
    shared: Option<Shared>,
    /// The pane has not read the last picture.
    unread: bool,
    /// There is something new to see.
    changed: bool,
    shown: bool,
    closing: bool,
    /// Its browser was there, and is not any more.
    gone: bool,
    /// What its question is answered with.
    question: Option<JsdialogCallback>,
    /// Who waits for the files it asked for.
    files: Option<FileDialogCallback>,
    /// How many times something was composed, or written.
    composed: u64,
    /// With its developer tools, or with what they are of.
    tie: Option<Arc<Tie>>,
    /// The windows it is opening, by the number CEF gives them.
    opening: Vec<(i32, PageId)>,
}

impl Page {
    pub fn new(
        owner: (Panes, u64),
        id: PageId,
        size: (u32, u32),
        scale: f64,
        shared: Shared,
        tell: Teller,
    ) -> Arc<Self> {
        let state = State {
            browser: None,
            width: size.0,
            height: size.1,
            scale: sane(scale),
            picture: Picture::default(),
            shared: Some(shared),
            unread: false,
            changed: false,
            shown: true,
            closing: false,
            gone: false,
            question: None,
            files: None,
            tie: None,
            composed: 0,
            opening: Vec::new(),
        };
        Arc::new(Self { id, pane: owner.1, panes: owner.0, tell, state: Mutex::new(state) })
    }

    /// Never kept while CEF is called: it may call back.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn tell(&self, event: &FromEngine) {
        (self.tell)(event);
    }

    pub fn main_frame(&self) -> Option<Frame> {
        self.browser()?.main_frame()
    }

    pub fn host(&self) -> Option<BrowserHost> {
        self.browser()?.host()
    }

    fn browser(&self) -> Option<Browser> {
        self.state().browser.clone()
    }

    /// Its browser is ready.
    pub fn take(&self, browser: Browser) {
        let (shown, closing) = {
            let mut state = self.state();
            state.browser = Some(browser.clone());
            (state.shown, state.closing)
        };
        let Some(host) = browser.host() else { return };
        if closing {
            // Not while it is being made.
            return tasks::later(move || host.close_browser(1));
        }
        // What was ordered before it was ready.
        host.was_resized();
        host.was_hidden(i32::from(!shown));
        host.set_focus(i32::from(shown));
    }

    /// Its browser is gone.
    pub fn lose(&self) {
        let mut state = self.state();
        (state.browser, state.shared, state.question, state.files) = (None, None, None, None);
        state.gone = true;
        let tie = state.tie.take();
        drop(state);
        if let Some(tie) = tie {
            tie.untie();
            // The other one: the tools go with their page, which goes on
            // without them.
            match tie.tools.upgrade().filter(|tools| tools.id != self.id) {
                Some(tools) => tasks::later(move || tools.close()),
                None => {
                    if let Some(target) = tie.target.upgrade() {
                        target.state().tie = None;
                    }
                }
            }
        }
        self.panes.forget(self.pane, self.id);
        self.tell(&FromEngine::Closed { page: self.id });
    }

    pub fn teller(&self) -> Teller {
        self.tell.clone()
    }

    /// A point of the page, in pixels.
    pub fn pixels(&self, x: i32, y: i32) -> (i32, i32) {
        let scale = self.state().scale;
        let pixels = |units: i32| (f64::from(units) * scale).round() as i32;
        (pixels(x), pixels(y))
    }

    /// It asked for files: another time, whoever waited gets none.
    pub fn wait_for_files(&self, callback: FileDialogCallback) {
        let before = self.state().files.replace(callback);
        before.iter().for_each(ImplFileDialogCallback::cancel);
    }

    /// Its size in pixels, and its scale.
    pub fn size(&self) -> ((u32, u32), f64) {
        let state = self.state();
        ((state.width, state.height), state.scale)
    }

    pub fn ask(&self, question: JsdialogCallback) {
        self.state().question = Some(question);
    }

    /// Nobody will answer.
    pub fn stop_asking(&self) {
        if self.state().question.take().is_some() {
            self.tell(&FromEngine::DialogClosed { page: self.id });
        }
    }

    pub fn opening(&self, popup: i32, page: PageId) {
        self.state().opening.push((popup, page));
    }

    /// The page of a window that could not be opened, if there was one.
    pub fn not_opened(&self, popup: i32) -> Option<PageId> {
        let state = self.state();
        state.opening.iter().find(|(number, _)| *number == popup).map(|(_, page)| *page)
    }

    /// Its size in the units of the page, and how many pixels each has.
    pub fn view(&self) -> (i32, i32, f64) {
        let state = self.state();
        let units = |pixels: u32| (f64::from(pixels.max(1)) / state.scale).ceil() as i32;
        (units(state.width), units(state.height), state.scale)
    }

    /// Changes the picture, and gives it to the pane when it can read it.
    pub fn paint(&self, change: impl FnOnce(&mut Picture, f64)) {
        let mut state = self.state();
        let scale = state.scale;
        change(&mut state.picture, scale);
        state.changed = true;
        drop(state);
        self.give_picture();
    }

    fn give_picture(&self) {
        let mut state = self.state();
        if !state.changed || state.unread || state.picture.page.width == 0 {
            return;
        }
        let (width, height) = (state.picture.page.width as u32, state.picture.page.height as u32);
        let bytes = state.picture.whole();
        let Some(shared) = state.shared.as_mut() else { return };
        if let Err(error) = shared.write(&bytes) {
            eprintln!("telier-web-cef: a picture: {error}");
            return;
        }
        let path = shared.path().to_string_lossy().into_owned();
        (state.changed, state.unread) = (false, true);
        drop(state);
        self.tell(&FromEngine::Picture { page: self.id, path, width, height });
    }

    /// Tells the history, when CEF has put it in order.
    pub fn tell_history(self: &Arc<Self>) {
        let page = self.clone();
        tasks::later(move || {
            let Some(host) = page.host() else { return };
            let found = Arc::new(Mutex::new((Vec::new(), 0)));
            host.navigation_entries(Some(&mut EntryVisitor::new(found.clone())), 0);
            let (urls, current) = found.lock().map(|found| found.clone()).unwrap_or_default();
            page.tell(&FromEngine::History { page: page.id, urls, current });
        });
    }

    pub fn is_gone(&self) -> bool {
        self.state().gone
    }

    pub fn close(&self) {
        self.state().closing = true;
        if let Some(host) = self.host() {
            host.close_browser(1);
        }
    }

    pub fn order(self: &Arc<Self>, order: ToEngine) {
        match order {
            ToEngine::Open { .. } => {}
            ToEngine::Navigate { url, .. } => {
                if let Some(frame) = self.browser().and_then(|browser| browser.main_frame()) {
                    frame.load_url(Some(&url.as_str().into()));
                }
            }
            ToEngine::Reload { .. } => self.browser().iter().for_each(ImplBrowser::reload),
            ToEngine::Stop { .. } => self.browser().iter().for_each(ImplBrowser::stop_load),
            ToEngine::Travel { steps, .. } => self.travel(steps),
            ToEngine::Resize { width, height, scale, .. } => {
                let mut state = self.state();
                (state.width, state.height, state.scale) = (width, height, sane(scale));
                drop(state);
                if let Some(host) = self.host() {
                    host.notify_screen_info_changed();
                    host.was_resized();
                }
            }
            ToEngine::Show { shown, .. } => {
                self.state().shown = shown;
                if let Some(host) = self.host() {
                    host.was_hidden(i32::from(!shown));
                    host.set_focus(i32::from(shown));
                    if shown {
                        host.invalidate(PaintElementType::VIEW);
                    }
                }
            }
            ToEngine::PictureRead { .. } => {
                self.state().unread = false;
                self.give_picture();
            }
            ToEngine::Key { key, .. } => {
                if let Some(host) = self.host() {
                    key_events(&key).iter().for_each(|event| host.send_key_event(Some(event)));
                }
            }
            ToEngine::Mouse { mouse, .. } => self.mouse(&mouse),
            ToEngine::Wheel { x, y, down, right, modifiers, .. } => {
                let event = self.mouse_event(x, y, flags(modifiers));
                let scale = self.state().scale;
                let units = |pixels: i32| (f64::from(pixels) / scale).round() as i32;
                if let Some(host) = self.host() {
                    host.send_mouse_wheel_event(Some(&event), units(-right), units(-down));
                }
            }
            ToEngine::Insert { text, .. } => {
                self.compose_again();
                // Nothing in particular is replaced: what is selected is.
                let nowhere = Range { from: u32::MAX, to: u32::MAX };
                if let Some(host) = self.host() {
                    host.ime_commit_text(Some(&text.as_str().into()), Some(&nowhere), 0);
                }
            }
            ToEngine::Copy { .. } => {
                // What was typed just before goes by another way, and may
                // arrive after.
                let page = self.clone();
                tasks::after(BEFORE_COPYING, move || page.copy());
            }
            ToEngine::Answer { accepted, text, .. } => {
                let question = self.state().question.take();
                if let Some(question) = question {
                    question.cont(i32::from(accepted), Some(&text.as_str().into()));
                }
            }
            ToEngine::Edit { command, .. } => self.edit(command),
            ToEngine::Files { paths, .. } => {
                let callback = self.state().files.take();
                match callback {
                    Some(callback) if paths.is_empty() => callback.cancel(),
                    Some(callback) => {
                        let mut list = CefStringList::new();
                        paths.iter().for_each(|path| {
                            list.append(path);
                        });
                        callback.cont(Some(&mut list));
                    }
                    None => {}
                }
            }
            ToEngine::Save { url, .. } => {
                if let Some(host) = self.host() {
                    host.start_download(Some(&url.as_str().into()));
                }
            }
            ToEngine::Inspect { x, y, .. } => self.inspect(x, y),
            ToEngine::Compose { text, caret, .. } => self.compose(&text, caret),
            ToEngine::StopDownload { .. } => {}
            ToEngine::Close { .. } => self.close(),
        }
    }

    fn copy(&self) {
        let browser = self.browser();
        let frame = browser.and_then(|browser| browser.focused_frame().or_else(|| browser.main_frame()));
        match frame {
            Some(frame) => crate::selection::ask(&frame),
            None => self.tell(&FromEngine::Copied { page: self.id, text: String::new() }),
        }
    }

    fn compose_again(&self) -> u64 {
        let mut state = self.state();
        state.composed += 1;
        state.composed
    }

    fn edit(&self, command: Edit) {
        let Some(browser) = self.browser() else { return };
        let Some(frame) = browser.focused_frame().or_else(|| browser.main_frame()) else { return };
        match command {
            Edit::Undo => frame.undo(),
            Edit::Redo => frame.redo(),
            Edit::Delete => frame.del(),
            Edit::SelectAll => frame.select_all(),
        }
    }

    /// The developer tools, as a page that this one opens; if they are open,
    /// they go to that point.
    fn inspect(self: &Arc<Self>, x: i32, y: i32) {
        let Some(host) = self.host() else { return };
        let event = self.mouse_event(x, y, 0);
        let point = (event.x, event.y);
        let tie = self.state().tie.clone();
        // Not the tools of the tools.
        if tie.as_ref().is_some_and(|tie| tie.tools.as_ptr() == Arc::as_ptr(self)) {
            return;
        }
        if let Some(tie) = tie {
            return tie.show(point);
        }
        let (size, scale) = self.size();
        let opened = self.panes.page(self.pane, None, size, scale, self.teller());
        let Ok(page) = opened.inspect_err(|error| eprintln!("telier-web-cef: the developer tools: {error}")) else {
            return;
        };
        let Some(tie) = crate::tools::Tie::new(self, &page, point) else {
            return self.panes.forget(self.pane, page.id);
        };
        self.state().tie = Some(tie.clone());
        page.state().tie = Some(tie);
        self.tell(&FromEngine::Opened { page: page.id, opener: self.id });
        // With the profile that the page sees, or none.
        let made = crate::panes::create(&page, crate::tools_page::URL, host.request_context());
        if let Err(error) = made {
            eprintln!("telier-web-cef: the developer tools: {error}");
            page.lose();
        }
    }

    /// What it says, if it is the tools of another page.
    pub fn say_as_tools(self: &Arc<Self>, message: &str) {
        let tie = self.state().tie.clone();
        if let Some(tie) = tie.filter(|tie| tie.tools.as_ptr() == Arc::as_ptr(self)) {
            tie.say(message);
        }
    }

    fn compose(self: &Arc<Self>, text: &str, caret: usize) {
        let Some(host) = self.host() else { return };
        let composed = self.compose_again();
        if text.is_empty() {
            let page = self.clone();
            return tasks::after(BEFORE_LEAVING, move || {
                if page.state().composed == composed {
                    host.ime_cancel_composition();
                }
            });
        }
        // CEF counts in units of UTF-16.
        let units = |text: &str| text.encode_utf16().count() as u32;
        let before: String = text.chars().take(caret).collect();
        let (whole, caret) = (Range { from: 0, to: units(text) }, units(&before));
        let underline = CompositionUnderline { range: whole, color: 0xff00_0000, ..Default::default() };
        let nowhere = Range { from: u32::MAX, to: u32::MAX };
        let caret = Range { from: caret, to: caret };
        host.ime_set_composition(Some(&text.into()), Some(&[underline]), Some(&nowhere), Some(&caret));
    }

    fn travel(&self, steps: i32) {
        let Some(browser) = self.browser() else { return };
        match steps {
            0 => {}
            1 => browser.go_forward(),
            -1 => browser.go_back(),
            steps => {
                if let Some(frame) = browser.main_frame() {
                    frame.execute_java_script(Some(&format!("history.go({steps})").as_str().into()), None, 0);
                }
            }
        }
    }

    fn mouse_event(&self, x: i32, y: i32, modifiers: u32) -> MouseEvent {
        let scale = self.state().scale;
        let units = |pixels: i32| (f64::from(pixels) / scale).floor() as i32;
        MouseEvent { x: units(x), y: units(y), modifiers }
    }

    fn mouse(&self, mouse: &Mouse) {
        let Some(host) = self.host() else { return };
        let event = self.mouse_event(mouse.x, mouse.y, flags(mouse.modifiers) | button_flag(mouse.button));
        let button = match mouse.button {
            Some(Button::Middle) => MouseButtonType::MIDDLE,
            Some(Button::Right) => MouseButtonType::RIGHT,
            Some(Button::Left) | None => MouseButtonType::LEFT,
        };
        let is_release = i32::from(mouse.action == Action::Release);
        match mouse.action {
            Action::Move => host.send_mouse_move_event(Some(&event), 0),
            _ => host.send_mouse_click_event(Some(&event), button, is_release, mouse.clicks.clamp(1, 3) as i32),
        }
    }
}

fn sane(scale: f64) -> f64 {
    if scale.is_finite() {
        scale.clamp(0.25, 8.0)
    } else {
        1.0
    }
}

type Found = Arc<Mutex<(Vec<String>, usize)>>;

wrap_navigation_entry_visitor! {
    struct EntryVisitor {
        found: Found,
    }

    impl NavigationEntryVisitor {
        fn visit(
            &self,
            entry: Option<&mut NavigationEntry>,
            current: ::std::os::raw::c_int,
            index: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if let (Some(entry), Ok(mut found)) = (entry, self.found.lock()) {
                found.0.push(CefString::from(&entry.url()).to_string());
                if current != 0 {
                    found.1 = usize::try_from(index).unwrap_or_default();
                }
            }
            1
        }
    }
}
