//! Diff panel. Live: the changes of a git working tree against `HEAD`,
//! untracked files included, refreshed as they happen. It also shows a
//! unified diff delivered to it (`git diff main | opcp send`), and then
//! stops following the tree. With a commit, it only shows its changes
//! against its first parent.
//!
//! The files changed go in a list, each with its lines added and removed,
//! and the diff of the one chosen beside it when the pane is wide enough;
//! if not, a click or Enter opens it in place of the list, and Escape,
//! Backspace, the left arrow or a click on its header go back.
//!
//! `telier-diff [--commit ID] [dir]`: the repository of `dir`, or of the directory it
//! starts in. In the list, arrows or j/k, PageUp/PageDown, Home/End or g/G
//! choose a file. In a diff, the same move through it; n/N next and
//! previous hunk, ]/[ next and previous file. q, or Escape where there is
//! nothing to go back to, closes it.

mod browse;
mod painting;
mod reading;
mod udiff;

use browse::{inside, Browse, Layout};
use panel_toolkit::{
    Bus, DrawContext, KeyInput, MouseAction, MouseButton, MouseInput, PanelApp, ScrollBarPointer, Waker,
};
use pixel_canvas::{Canvas, Typeface};
use reading::{commit_diff, commit_named, repo_root, working_diff};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use system_fonts::typeface_matching;
use udiff::{File, Row};

/// How often the working tree is checked.
const POLL: Duration = Duration::from_secs(1);
/// The blocks after a file's counts, coloured in their proportion.
const BLOCKS: usize = 5;

#[derive(Default)]
struct Shared {
    /// The repository followed; `None` once a diff has been delivered.
    root: Option<PathBuf>,
    /// The latest diff of the tree, not yet taken by the panel.
    latest: Option<Result<String, String>>,
}

/// How the last frame was laid out, for the pointer and the keys.
#[derive(Clone, Copy)]
struct Drawn {
    layout: Layout,
    /// The height of a file's row in the list and of a diff's header.
    row_height: i32,
    list_rows: usize,
    diff_rows: usize,
}

struct Diff {
    /// The commit shown, by its whole identifier, instead of the tree.
    commit: Option<String>,
    shared: Arc<Mutex<Shared>>,
    /// What the title says: the repository or the delivered file.
    name: String,
    files: Vec<File>,
    error: Option<String>,
    /// Whether there is something to show yet.
    loaded: bool,
    font: Box<dyn Typeface>,
    browse: Browse,
    drawn: Option<Drawn>,
    list_bar: ScrollBarPointer,
    diff_bar: ScrollBarPointer,
    /// Where the pointer is, for the wheel.
    pointer: (f64, f64),
    quit: bool,
}

impl Diff {
    fn show(&mut self, text: Result<String, String>) {
        // Stay on the same file across refreshes.
        let before = self.files.get(self.browse.selected).map(|file| file.path.clone());
        match text {
            Ok(text) => {
                self.files = udiff::parse(&text);
                self.error = None;
            }
            Err(error) => {
                self.files.clear();
                self.error = Some(error);
            }
        }
        let paths: Vec<&str> = self.files.iter().map(|file| file.path.as_str()).collect();
        self.browse.refresh(before.as_deref(), &paths);
        self.loaded = true;
    }

    /// The rows of the diff of the file chosen.
    fn rows(&self) -> Vec<Row> {
        self.files.get(self.browse.selected).map(udiff::rows).unwrap_or_default()
    }

    fn seek(&mut self, forward: bool, is: impl Fn(Row) -> bool) {
        if let Some(index) = udiff::seek(&self.rows(), self.browse.diff_top, forward, is) {
            self.browse.diff_top = index;
        }
    }

    fn list_key(&mut self, key: &KeyInput, rows: usize) -> bool {
        let count = self.files.len();
        let selected = self.browse.selected as isize;
        let step = match (key.key.as_deref(), key.text.as_deref()) {
            (Some("Escape"), _) | (_, Some("q")) => {
                self.quit = true;
                return true;
            }
            (Some("Enter" | "ArrowRight"), _) | (_, Some("l")) => {
                self.browse.open(self.browse.selected);
                return true;
            }
            (Some("ArrowDown"), _) | (_, Some("j")) => 1,
            (Some("ArrowUp"), _) | (_, Some("k")) => -1,
            (Some("PageDown"), _) | (_, Some(" ")) => rows as isize,
            (Some("PageUp"), _) => -(rows as isize),
            (Some("Home"), _) | (_, Some("g")) => -selected,
            (Some("End"), _) | (_, Some("G")) => count as isize - 1 - selected,
            _ => return false,
        };
        self.browse.step(step, count, rows);
        true
    }

    fn diff_key(&mut self, key: &KeyInput, drawn: Option<Drawn>) -> bool {
        let page = drawn.map_or(1, |drawn| drawn.diff_rows).max(1);
        let list_rows = drawn.map_or(1, |drawn| drawn.list_rows);
        let back = drawn.is_some_and(|drawn| drawn.layout.back);
        let last = self.rows().len().saturating_sub(1);
        let top = &mut self.browse.diff_top;
        match (key.key.as_deref(), key.text.as_deref()) {
            (Some("Escape" | "Backspace" | "ArrowLeft"), _) if back => self.browse.opened = false,
            (Some("Escape"), _) | (_, Some("q")) => self.quit = true,
            (Some("ArrowDown"), _) | (_, Some("j")) => *top = (*top + 1).min(last),
            (Some("ArrowUp"), _) | (_, Some("k")) => *top = top.saturating_sub(1),
            (Some("PageDown"), _) | (_, Some(" ")) => *top = (*top + page).min(last),
            (Some("PageUp"), _) => *top = top.saturating_sub(page),
            (Some("Home"), _) | (_, Some("g")) => *top = 0,
            (Some("End"), _) | (_, Some("G")) => *top = last.saturating_sub(page.saturating_sub(1)),
            (_, Some("n")) => self.seek(true, |row| matches!(row, Row::Hunk(_))),
            (_, Some("N")) => self.seek(false, |row| matches!(row, Row::Hunk(_))),
            (_, Some("]")) => self.browse.step(1, self.files.len(), list_rows),
            (_, Some("[")) => self.browse.step(-1, self.files.len(), list_rows),
            _ => return false,
        }
        true
    }
}

impl PanelApp for Diff {
    fn accepts(&self) -> Vec<&'static str> {
        vec!["text/x-diff", "text/x-patch"]
    }

    fn start(&mut self, waker: Waker) {
        let shared = self.shared.clone();
        let commit = self.commit.clone();
        std::thread::spawn(move || {
            let mut last: Option<Result<String, String>> = None;
            loop {
                let root = shared.lock().unwrap().root.clone();
                if let Some(root) = root {
                    let now = commit.as_ref().map_or_else(|| working_diff(&root), |id| commit_diff(&root, id));
                    if last.as_ref() != Some(&now) {
                        last = Some(now.clone());
                        shared.lock().unwrap().latest = Some(now);
                        waker.wake();
                    }
                }
                // A commit never changes.
                if commit.is_some() {
                    return;
                }
                std::thread::sleep(POLL);
            }
        });
    }

    fn wake(&mut self) -> bool {
        let latest = {
            let mut shared = self.shared.lock().unwrap();
            if shared.root.is_none() {
                return false;
            }
            shared.latest.take()
        };
        match latest {
            Some(text) => {
                self.show(text);
                true
            }
            None => false,
        }
    }

    fn deliver(&mut self, path: &str, _media_type: Option<&str>, _new_tab: bool) -> bool {
        self.shared.lock().unwrap().root = None;
        self.name = Path::new(path).file_name().map_or_else(|| path.into(), |name| name.to_string_lossy().into_owned());
        self.files.clear();
        self.browse = Browse::default();
        let text = std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        self.show(text.map_err(|error| format!("cannot read {path}: {error}")));
        true
    }

    /// The wheel moves the list or the diff, whichever is under the pointer.
    fn scroll(&mut self, lines: i32) -> bool {
        let (x, y) = self.pointer;
        let over_list = self.drawn.and_then(|drawn| drawn.layout.list).is_some_and(|list| inside(list, x, y));
        let showing_diff = self.drawn.is_some_and(|drawn| drawn.layout.diff.is_some());
        if over_list || !showing_diff {
            let last = self.files.len().saturating_sub(1);
            self.browse.list_top = self.browse.list_top.saturating_add_signed(lines as isize).min(last);
        } else {
            let last = self.rows().len().saturating_sub(1);
            self.browse.diff_top = self.browse.diff_top.saturating_add_signed(lines as isize).min(last);
        }
        true
    }

    fn key(&mut self, key: &KeyInput, _bus: &mut Bus) -> bool {
        let drawn = self.drawn;
        match drawn {
            Some(drawn) if drawn.layout.diff.is_none() => self.list_key(key, drawn.list_rows.max(1)),
            _ => self.diff_key(key, drawn),
        }
    }

    fn mouse(&mut self, mouse: &MouseInput, _bus: &mut Bus) -> bool {
        self.pointer = (mouse.x, mouse.y);
        let holds = mouse.holds_left();
        let on_list = self.list_bar.pointer(mouse.x, mouse.y, holds);
        let on_diff = self.diff_bar.pointer(mouse.x, mouse.y, holds);
        if let Some(first) = on_list {
            self.browse.list_top = first;
        }
        if let Some(first) = on_diff {
            self.browse.diff_top = first;
        }
        if on_list.is_some() || on_diff.is_some() {
            return true;
        }
        let pressed = mouse.action == MouseAction::Press && mouse.button == Some(MouseButton::Left);
        let Some(drawn) = self.drawn.filter(|_| pressed) else { return false };
        if let Some(list) = drawn.layout.list {
            if let Some(index) = self.browse.file_at(list, drawn.row_height, mouse.y, self.files.len()) {
                if inside(list, mouse.x, mouse.y) {
                    self.browse.open(index);
                    return true;
                }
            }
        }
        if let Some((x, y, width, _)) = drawn.layout.diff.filter(|_| drawn.layout.back) {
            if inside((x, y, width, drawn.row_height), mouse.x, mouse.y) {
                self.browse.opened = false;
                return true;
            }
        }
        false
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        self.paint(canvas, context);
    }

    fn title(&self) -> Option<String> {
        let file_count = self.files.len();
        Some(match file_count {
            0 => self.name.clone(),
            1 => format!("{} · 1 file", self.name),
            _ => format!("{} · {file_count} files", self.name),
        })
    }

    fn pointer_shape(&self) -> Option<String> {
        Some("default".into())
    }

    fn done(&self) -> bool {
        self.quit
    }
}

/// The commit and the folder of the arguments.
fn read_arguments(arguments: impl IntoIterator<Item = String>) -> Result<(Option<String>, PathBuf), String> {
    let (mut commit, mut folder) = (None, PathBuf::from("."));
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == "--commit" {
            commit = Some(arguments.next().ok_or("--commit needs a commit")?);
        } else {
            folder = argument.into();
        }
    }
    Ok((commit, folder))
}

fn main() -> anyhow::Result<()> {
    let (wanted, folder) = read_arguments(std::env::args().skip(1)).map_err(anyhow::Error::msg)?;
    let (mut root, mut error) = match repo_root(&folder) {
        Ok(found_root) => (Some(found_root), None),
        // A bare repository has no top.
        Err(_) if wanted.is_some() => (Some(folder), None),
        Err(error) => (None, Some(format!("not a git repository ({error}); waiting for a diff"))),
    };
    let mut name =
        root.as_deref().and_then(Path::file_name).map_or_else(|| "diff".into(), |name| name.to_string_lossy().into());
    let mut commit = None;
    if let (Some(wanted), Some(found_root)) = (&wanted, &root) {
        match commit_named(found_root, wanted) {
            Ok((id, subject)) => {
                name = format!("{} {subject}", id.get(..8).unwrap_or(&id));
                commit = Some(id);
            }
            Err(why) => {
                error = Some(format!("no commit {wanted} ({why})"));
                root = None;
            }
        }
    }
    panel_toolkit::run(&mut Diff {
        commit,
        shared: Arc::new(Mutex::new(Shared { root, latest: None })),
        name,
        files: Vec::new(),
        loaded: error.is_some(),
        error,
        font: typeface_matching("monospace").expect("no usable font was found"),
        browse: Browse::default(),
        drawn: None,
        list_bar: ScrollBarPointer::default(),
        diff_bar: ScrollBarPointer::default(),
        pointer: (0.0, 0.0),
        quit: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments() {
        let read = |arguments: &[&str]| read_arguments(arguments.iter().map(ToString::to_string));
        assert_eq!(read(&[]), Ok((None, ".".into())));
        assert_eq!(read(&["/x"]), Ok((None, "/x".into())));
        assert_eq!(read(&["--commit", "abc", "/x"]), Ok((Some("abc".into()), "/x".into())));
        assert!(read(&["--commit"]).is_err());
    }
}
