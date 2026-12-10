//! The tree as it is seen: which rows are in sight, and what each key and
//! each movement of the pointer does. A file opens with `Enter` or a double
//! click in a new tab of the pane that shows it, and with `Shift+Enter` or a
//! triple click instead of what that pane shows: a double click on a file
//! waits for a third press until the time of a double click is over.

use crate::session::{Event, Session};
use crate::tree::Row;
use file_icons::Icons;
use panel_protocol::{KeyInput, MouseAction, MouseButton, MouseInput};
use pixel_canvas::ScrollBarPointer;
use std::path::PathBuf;
use std::time::Duration;

mod paint;
#[cfg(test)]
mod tests;

/// Two presses on the same row within this time make a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// A file to open in the pane that shows it: in a new tab, or instead of
/// what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub path: PathBuf,
    pub new_tab: bool,
}

/// Where things are, in pixels, as last painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    /// Above the first row.
    pub top: i32,
    pub row_height: i32,
    /// To the left of the arrow of the root.
    pub left: i32,
    /// What each folder it is inside moves a row to the right, and the width
    /// of its arrow.
    pub indent: i32,
    /// The rows that fit whole.
    pub page: usize,
    /// How far a file is dragged before the drag starts.
    pub drag_start: i32,
}

pub struct View {
    session: Session,
    geometry: Geometry,
    /// The first row in sight.
    top: usize,
    /// The row of the last press, when it was and how many presses in a
    /// row it ends, for double and triple clicks.
    last_press: Option<(PathBuf, Duration, u8)>,
    /// A file double clicked, opened in a new tab at this time unless a
    /// third press comes first.
    waiting: Option<(PathBuf, Duration)>,
    /// The file to open, until it is taken.
    opening: Option<Opening>,
    /// The file the button is down on, and where it went down.
    pressed: Option<(PathBuf, (f64, f64))>,
    /// The file that starts to be dragged, until it is taken.
    dragged: Option<PathBuf>,
    /// What paints the icon of each row, if they have one.
    icons: Option<Box<dyn Icons>>,
    scroll_bar: ScrollBarPointer,
}

impl View {
    pub fn new(session: Session, icons: Option<Box<dyn Icons>>) -> Self {
        let geometry = Geometry { top: 0, row_height: 1, left: 0, indent: 1, page: 1, drag_start: 1 };
        Self {
            session,
            geometry,
            top: 0,
            last_press: None,
            waiting: None,
            opening: None,
            pressed: None,
            dragged: None,
            icons,
            scroll_bar: ScrollBarPointer::default(),
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// What arrived from the disk ([`Session::handle`]): what is in sight
    /// stays where it is. Returns whether there is something else to show.
    pub fn handle(&mut self, events: impl IntoIterator<Item = Event>) -> bool {
        let first = self.session.rows().get(self.top).map(|row| row.path.clone());
        let selected_in_sight = self.in_sight(self.session.selected_index());
        if !self.session.handle(events) {
            return false;
        }
        // At the very top, it stays there.
        if let Some(first) = first.filter(|_| self.top > 0) {
            self.top = self.session.rows().iter().position(|row| row.path == first).unwrap_or(self.top);
        }
        if selected_in_sight {
            self.reveal();
        }
        self.clamp();
        true
    }

    /// When [`View::tick`] has something to do: the disk's, or a double
    /// click that waits for a third press.
    pub fn next_due(&self) -> Option<Duration> {
        let waiting = self.waiting.as_ref().map(|(_, due)| *due);
        [self.session.next_due(), waiting].into_iter().flatten().min()
    }

    /// The time is `now`: a double click that waited long enough opens its
    /// file in a new tab.
    pub fn tick(&mut self, now: Duration) {
        if let Some((path, _)) = self.waiting.take_if(|(_, due)| *due <= now) {
            self.opening = Some(Opening { path, new_tab: true });
        }
    }

    /// The file to open, once.
    pub fn take_opening(&mut self) -> Option<Opening> {
        self.opening.take()
    }

    /// The panel gets the focus.
    pub fn focus(&mut self) {
        self.session.focus();
    }

    fn in_sight(&self, index: usize) -> bool {
        (self.top..self.top + self.geometry.page).contains(&index)
    }

    fn clamp(&mut self) {
        self.top = self.top.min(self.session.rows().len().saturating_sub(self.geometry.page));
    }

    /// Brings the row selected into sight.
    fn reveal(&mut self) {
        let index = self.session.selected_index();
        self.top = self.top.clamp((index + 1).saturating_sub(self.geometry.page), index);
    }

    /// The wheel. Returns whether there is something else to show.
    pub fn scroll(&mut self, lines: i32) -> bool {
        let before = self.top;
        self.top = self.top.saturating_add_signed(lines as isize);
        self.clamp();
        self.top != before
    }

    fn select_index(&mut self, index: usize) {
        if let Some(row) = self.session.rows().get(index) {
            let path = row.path.clone();
            self.session.select(&path);
        }
    }

    fn toggle(&mut self, row: &Row) {
        if row.unfolded {
            self.session.fold(&row.path);
        } else {
            self.session.unfold(&row.path);
        }
    }

    /// Returns whether it was one of the tree's.
    pub fn key(&mut self, key: &KeyInput) -> bool {
        if key.ctrl || key.alt || key.meta {
            return false;
        }
        let at = self.session.selected_index();
        let last = self.session.rows().len().saturating_sub(1);
        let page = self.geometry.page;
        if key.key.as_deref() == Some("Enter") {
            let Some(row) = self.session.rows().get(at).filter(|row| !row.kind.unfolds()) else { return false };
            self.opening = Some(Opening { path: row.path.clone(), new_tab: !key.shift });
            return true;
        }
        match key.key.as_deref() {
            Some("ArrowUp") => self.select_index(at.saturating_sub(1)),
            Some("ArrowDown") => self.select_index((at + 1).min(last)),
            Some("PageUp") => self.select_index(at.saturating_sub(page)),
            Some("PageDown") => self.select_index((at + page).min(last)),
            Some("Home") => self.select_index(0),
            Some("End") => self.select_index(last),
            Some("ArrowRight") => self.enter(at),
            Some("ArrowLeft") => self.leave(at),
            _ => return false,
        }
        self.reveal();
        self.clamp();
        true
    }

    /// Unfolds the row, or goes to the first one inside.
    fn enter(&mut self, at: usize) {
        let Some(row) = self.session.rows().get(at).cloned() else { return };
        if row.kind.unfolds() && !row.unfolded {
            self.toggle(&row);
        } else if self.session.rows().get(at + 1).is_some_and(|next| next.depth > row.depth) {
            self.select_index(at + 1);
        }
    }

    /// Folds the row, or goes to the folder it is in.
    fn leave(&mut self, at: usize) {
        let Some(row) = self.session.rows().get(at).cloned() else { return };
        if row.unfolded {
            self.toggle(&row);
        } else if let Some(parent) = self.session.rows()[..at].iter().rposition(|above| above.depth < row.depth) {
            self.select_index(parent);
        }
    }

    /// Returns whether there is something else to show.
    pub fn mouse(&mut self, mouse: &MouseInput, now: Duration) -> bool {
        if let Some(first) = self.scroll_bar.pointer(mouse.x, mouse.y, mouse.holds_left()) {
            self.top = first;
            self.clamp();
            return true;
        }
        if mouse.action == MouseAction::Move {
            self.drag(mouse);
            return false;
        }
        if mouse.button == Some(MouseButton::Left) {
            self.pressed = None;
        }
        if mouse.action != MouseAction::Press || mouse.button != Some(MouseButton::Left) {
            return false;
        }
        let last_press = self.last_press.take();
        let Some(row) = self.row_at(mouse.y).cloned() else { return false };
        let arrow = self.geometry.left + self.geometry.indent * row.depth as i32;
        let on_arrow = (arrow..arrow + self.geometry.indent).contains(&(mouse.x as i32));
        if row.kind.unfolds() && on_arrow {
            self.toggle(&row);
            self.clamp();
            return true;
        }
        self.session.select(&row.path);
        let presses = match last_press {
            Some((path, at, presses)) if path == row.path && now.saturating_sub(at) < DOUBLE_CLICK => presses + 1,
            _ => 1,
        };
        if row.kind.unfolds() {
            if presses == 2 {
                self.toggle(&row);
                self.clamp();
            } else {
                self.last_press = Some((row.path, now, 1));
            }
            return true;
        }
        self.pressed = Some((row.path.clone(), (mouse.x, mouse.y)));
        match presses {
            2 => {
                self.waiting = Some((row.path.clone(), now + DOUBLE_CLICK));
                self.last_press = Some((row.path, now, 2));
            }
            3 => {
                self.waiting = None;
                self.opening = Some(Opening { path: row.path, new_tab: false });
            }
            _ => self.last_press = Some((row.path, now, 1)),
        }
        true
    }

    /// The pointer moved: far enough from where a file was pressed, it is
    /// dragged.
    fn drag(&mut self, mouse: &MouseInput) {
        let far_enough = f64::from(self.geometry.drag_start);
        let is_far = |&mut (_, (x, y)): &mut (PathBuf, (f64, f64))| (mouse.x - x).hypot(mouse.y - y) > far_enough;
        if let Some((path, _)) = self.pressed.take_if(is_far) {
            self.last_press = None;
            self.waiting = None;
            self.dragged = Some(path);
        }
    }

    /// The file that starts to be dragged, once.
    pub fn take_dragged(&mut self) -> Option<PathBuf> {
        self.dragged.take()
    }

    fn row_at(&self, y: f64) -> Option<&Row> {
        let y = y as i32 - self.geometry.top;
        let index = usize::try_from(y.div_euclid(self.geometry.row_height)).ok()?;
        self.session.rows().get(self.top + index)
    }
}
