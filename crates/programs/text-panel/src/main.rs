//! Text panel: files to read and edit, one in each tab ([`tabs`]), each
//! read again when it changes on disk without taking what is not written.
//! Without a file, it waits for content delivered to it.

mod drawing;
mod formatted;
mod keeping;
mod keys;
mod pointer;
mod tabs;
mod watching;

use panel_protocol::{Copied, ToHost};
use panel_toolkit::{Bus, Clipboard, ScrollBarPointer, Showing, TextArea, Waker};
use pixel_canvas::Typeface;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;
use syntax_highlighting::{Grammars, Highlighter};
use system_fonts::typeface_matching;
use text_core::editing::{Editor, Motion, Position};
use text_core::following::line_after_change;
use text_core::layout::Layout;
use watching::FileWatch;

/// The type the formatted view shows, as its control in `panels/text.toml`.
const MARKDOWN: &str = "text/markdown";

/// Where the text was painted, for the pointer and the input methods.
#[derive(Debug, Default, Clone, Copy)]
struct View {
    left: i32,
    top: i32,
    line_height: i32,
    advance: f32,
    rows: usize,
    columns: usize,
}

/// What can be done when the file changed on disk with changes here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiskChoice {
    KeepMine,
    TakeDisk,
}

/// A file, in a tab.
struct Text {
    path: PathBuf,
    /// Its media type: as the sender of a delivery said, or as the file is.
    media_type: Option<String>,
    editor: Editor,
    grammars: Rc<Grammars>,
    /// The colours of its code, if it has a grammar.
    highlighter: Option<Highlighter>,
    /// Why it cannot be edited (it cannot be read, or it is not text), if so.
    problem: Option<String>,
    /// The last thing to say at the foot (written, or why not).
    notice: Option<String>,
    watch: Option<FileWatch>,
    font: Rc<dyn Typeface>,
    /// First row shown (after cutting long lines).
    top: usize,
    /// Whether the next drawing brings the cursor into view.
    follow_cursor: bool,
    view: View,
    scroll_bar: ScrollBarPointer,
    /// The pointer is selecting text, from a press until it is let go.
    selecting: bool,
    last_press: Option<(Instant, Position)>,
    /// The buttons of the notice of a change on disk, as last painted.
    disk_buttons: Vec<(DiskChoice, (i32, i32, i32, i32))>,
    /// Where the pointer is not over the text (scroll bar, notice).
    pointer_off_text: bool,
    caret: Option<TextArea>,
    /// Markdown shown formatted, read only, in place of its text.
    formatted: bool,
    formatted_view: FormattedView,
    /// The view goes to the end of the text whenever it changes on disk.
    following: bool,
    /// The text not written that is in its file of the state folder, by
    /// its hash, if one is.
    copied: Option<u64>,
    /// The first line shown, as of the last drawing.
    top_line: usize,
    /// The line to show first at the next drawing of the text.
    wanted_top_line: Option<usize>,
}

/// The formatted view as last laid out, and where it is.
#[derive(Default)]
struct FormattedView {
    fonts: Option<formatted::Fonts>,
    rows: Vec<formatted::Row>,
    /// The text and the measures the rows are of.
    laid_out: Option<(String, formatted::Measures)>,
    top: usize,
    /// Rows shown, as of the last drawing.
    shown: usize,
    /// The line of the text to show first, once the rows are laid out.
    wanted_line: Option<usize>,
}

impl Text {
    /// The file at `path`, not read yet; none, waiting for content.
    fn new(path: PathBuf, font: Rc<dyn Typeface>, grammars: Rc<Grammars>) -> Self {
        Text {
            path,
            media_type: None,
            editor: Editor::new(""),
            grammars,
            highlighter: None,
            problem: None,
            notice: None,
            watch: None,
            font,
            top: 0,
            follow_cursor: false,
            view: View::default(),
            scroll_bar: ScrollBarPointer::default(),
            selecting: false,
            last_press: None,
            disk_buttons: Vec::new(),
            pointer_off_text: false,
            caret: None,
            formatted: false,
            formatted_view: FormattedView::default(),
            following: false,
            copied: None,
            top_line: 0,
            wanted_top_line: None,
        }
    }

    /// Reads the file and watches it, waking the panel with `waker` when it
    /// changes.
    fn start(&mut self, waker: Waker) {
        let mut watch = FileWatch::new(waker);
        self.load();
        if !self.path.as_os_str().is_empty() {
            watch.watch(&self.path);
        }
        self.watch = Some(watch);
    }

    /// Whether it shows the file at `path`.
    fn shows(&self, path: &std::path::Path) -> bool {
        !self.path.as_os_str().is_empty() && std::path::absolute(&self.path).ok() == std::path::absolute(path).ok()
    }

    fn editable(&self) -> bool {
        self.problem.is_none()
    }

    /// Reads the file from the start, with the colours of its grammar;
    /// Markdown that is there, formatted.
    fn load(&mut self) {
        self.read();
        let is_markdown = self.media_type.as_deref() == Some(MARKDOWN);
        self.formatted = is_markdown && self.notice.is_none() && self.problem.is_none();
        let first_line = self.editor.lines()[0].as_str();
        self.highlighter = Highlighter::for_file(self.grammars.clone(), &self.path, first_line);
    }

    /// Reads the file; a file that is not there is a new one, written when
    /// it is saved.
    fn read(&mut self) {
        self.problem = None;
        self.notice = None;
        self.top = 0;
        if self.path.as_os_str().is_empty() {
            self.editor = Editor::new("");
            self.notice = Some("waiting for content".into());
            return;
        }
        if self.media_type.is_none() {
            self.media_type = content_sending::media_type(&self.path);
        }
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                if bytes.contains(&0) {
                    self.problem = Some("not text: read only".into());
                }
                let text = match String::from_utf8(bytes) {
                    Ok(text) => text,
                    Err(error) => {
                        self.problem.get_or_insert("not UTF-8: read only".into());
                        String::from_utf8_lossy(error.as_bytes()).into_owned()
                    }
                };
                self.editor = Editor::new(&text);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.editor = Editor::new("");
                self.notice = Some("new file".into());
            }
            Err(error) => {
                self.editor = Editor::new("");
                self.problem = Some(format!("cannot read it: {error}"));
            }
        }
    }

    /// Shows the file at `path`, of `media_type` if it is known.
    fn open(&mut self, path: &str, media_type: Option<&str>) {
        self.path = PathBuf::from(path);
        self.media_type = media_type.map(str::to_string);
        if let Some(watch) = &mut self.watch {
            watch.watch(&self.path);
        }
        self.load();
    }

    /// The file changed on disk: shown if there are no changes here, the
    /// cursor and the view with their lines.
    fn read_again(&mut self) -> bool {
        if !self.editable() {
            let (top, formatted) = (self.top, self.formatted);
            self.load();
            (self.top, self.formatted) = (top, formatted);
            return true;
        }
        // Gone: what is here stays, to be written again.
        let Ok(bytes) = std::fs::read(&self.path) else { return false };
        let Ok(text) = String::from_utf8(bytes) else {
            self.load();
            return true;
        };
        if let Some(old) = self.editor.read_again(&text) {
            self.follow_top(&old);
        }
        if self.following {
            self.go_to_the_end();
        }
        true
    }

    /// The cursor and the view at the end of the text.
    fn go_to_the_end(&mut self) {
        self.editor.move_cursor(Motion::TextEnd, false);
        self.follow_cursor = true;
        self.formatted_view.top = usize::MAX;
    }

    /// Shows Markdown formatted or as text, from the same line.
    fn show_formatted(&mut self, formatted: bool) {
        if formatted == self.formatted {
            return;
        }
        let columns = self.view.columns.max(1);
        if formatted {
            let line = Layout::new(self.editor.lines(), columns).line_at(self.top).0;
            self.formatted_view.wanted_line = Some(line);
        } else if let Some(row) = self.formatted_view.rows.get(self.formatted_view.top) {
            self.top = Layout::new(self.editor.lines(), columns).first_row(row.line);
            self.follow_cursor = false;
        }
        self.formatted = formatted;
        self.wanted_top_line = None;
    }

    /// Keeps the first row shown on its line after the text was `old`.
    fn follow_top(&mut self, old: &[String]) {
        let columns = self.view.columns.max(1);
        let (line, row) = Layout::new(old, columns).line_at(self.top);
        let line = line_after_change(old, self.editor.lines(), line);
        self.top = Layout::new(self.editor.lines(), columns).first_row(line) + row;
    }

    fn choose(&mut self, choice: DiskChoice) {
        match choice {
            DiskChoice::KeepMine => self.editor.keep_mine(),
            DiskChoice::TakeDisk => {
                if let Some(old) = self.editor.take_disk() {
                    self.follow_top(&old);
                }
            }
        }
    }

    /// Writes the text to its file, unless the file changed since it was
    /// read or written here.
    fn save(&mut self) {
        if self.path.as_os_str().is_empty() || !self.editable() {
            return;
        }
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                if !self.editor.may_write_over(&String::from_utf8_lossy(&bytes)) {
                    return;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                self.notice = Some(format!("cannot read it before writing: {error}"));
                return;
            }
        }
        match std::fs::write(&self.path, self.editor.text()) {
            Ok(()) => {
                self.editor.written();
                self.notice = Some("written".into());
            }
            Err(error) => self.notice = Some(format!("cannot write it: {error}")),
        }
    }

    fn copy(&self, which: Clipboard, bus: &mut Bus) {
        if let Some(text) = self.editor.selected_text() {
            bus.ask(&ToHost::ClipboardSet { content: Copied::Text { text }, which });
        }
    }
}

impl Text {
    /// The file changed on disk, if it did since the last time asked.
    fn changed_on_disk(&self) -> bool {
        self.watch.as_ref().is_some_and(FileWatch::take_changed)
    }

    fn scroll(&mut self, lines: i32) -> bool {
        if self.formatted {
            self.formatted_view.top = self.formatted_view.top.saturating_add_signed(lines as isize);
            return true;
        }
        self.top = self.top.saturating_add_signed(lines as isize);
        self.follow_cursor = false;
        true
    }

    fn paste(&mut self, text: &str) -> bool {
        if !self.editable() || text.is_empty() {
            return false;
        }
        self.editor.type_text(text);
        self.follow_cursor = true;
        true
    }

    fn control(&mut self, name: &str) -> bool {
        match name {
            "formatted" => self.show_formatted(!self.formatted),
            "follow" => {
                self.following = !self.following;
                if self.following {
                    self.go_to_the_end();
                }
            }
            _ => return false,
        }
        true
    }

    fn controls_on(&self) -> Vec<String> {
        let on = [("formatted", self.formatted), ("follow", self.following)];
        on.iter().filter(|(_, on)| *on).map(|(name, _)| name.to_string()).collect()
    }

    fn title(&self) -> Option<String> {
        let name = self.path.file_name()?.to_string_lossy();
        Some(if self.editor.modified() { format!("{name} ●") } else { name.into_owned() })
    }

    fn showing(&self) -> Option<Showing> {
        if self.path.as_os_str().is_empty() {
            return None;
        }
        let path = std::path::absolute(&self.path).ok()?;
        Some(Showing { path: path.to_string_lossy().into_owned(), media_type: self.media_type.clone() })
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_default();
    let font: Rc<dyn Typeface> = Rc::from(typeface_matching("monospace").expect("no usable font was found"));
    panel_toolkit::run(&mut tabs::TextPanel::new(Text::new(PathBuf::from(path), font, Rc::default())))
}
