//! The history as it is seen: what is in sight, and what each key and each
//! movement of the pointer does.

use crate::actions::{self, Action, Effect};
use crate::lanes::Lanes;
use crate::model::ReferenceKind;
use crate::ports::{Answer, Clock, Query, Worker};
use crate::session::{selected_by, Selected, Session};
use layout::{Layout, MenuPlace, Zone};
use panel_protocol::{KeyInput, MouseAction, MouseButton, MouseInput, TextArea};
use pixel_canvas::ScrollBarPointer;
use std::time::Duration;

mod layout;
mod paint;
mod rows;
#[cfg(test)]
mod tests;

/// Two presses on the same row within this time make a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writing {
    Commits,
    Branches,
    Filter,
}

struct Menu {
    place: MenuPlace,
    actions: Vec<Action>,
    /// The row under the pointer or chosen with the keys.
    at: Option<usize>,
}

pub struct Screen {
    session: Session,
    layout: Layout,
    /// What the keys go to.
    writing: Writing,
    filter: String,
    /// The first commit in sight, and the first branch.
    top: usize,
    branches_top: usize,
    menu: Option<Menu>,
    /// Where the menu was asked for: it opens when its width is known.
    menu_asked: Option<(i32, i32)>,
    last_press: Option<(Selected, Duration)>,
    pointer: (i32, i32),
    effects: Vec<Effect>,
    branches_bar: ScrollBarPointer,
    commits_bar: ScrollBarPointer,
}

impl Screen {
    pub fn new(worker: Box<dyn Worker>, lanes: Box<dyn Lanes>, clock: Box<dyn Clock>) -> Self {
        Self {
            session: Session::new(worker, lanes, clock),
            layout: Layout { row_height: 1, page: 1, ..Layout::default() },
            writing: Writing::Commits,
            filter: String::new(),
            top: 0,
            branches_top: 0,
            menu: None,
            menu_asked: None,
            last_press: None,
            pointer: (0, 0),
            effects: Vec::new(),
            branches_bar: ScrollBarPointer::default(),
            commits_bar: ScrollBarPointer::default(),
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// What has to be done outside, since the last time.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn tick(&mut self) {
        self.session.tick();
    }

    /// The panel gets the focus.
    pub fn focus(&mut self) {
        self.session.poll();
    }

    /// What is in sight stays where it is. Returns whether there is
    /// something else to show.
    pub fn handle(&mut self, answers: impl IntoIterator<Item = Answer>) -> bool {
        let first = self.session.row(self.top).map(|row| selected_by(&row));
        let was_in_sight = self.selected_in_sight();
        let mut is_other = false;
        for answer in answers {
            is_other |= self.session.handle(answer);
        }
        if let Some(first) = first.filter(|_| self.top > 0) {
            self.top = self.session.index_of(&first).unwrap_or(self.top);
        }
        self.settle(was_in_sight);
        is_other
    }

    fn selected_in_sight(&self) -> bool {
        let sight = self.top..self.top + self.layout.page;
        self.session.selected_index().is_some_and(|index| sight.contains(&index))
    }

    /// After something changed: nothing is past the end, what is in sight
    /// is there, and so is the row selected, if it has to be.
    fn settle(&mut self, reveal: bool) {
        if let Some(index) = self.session.selected_index().filter(|_| reveal) {
            self.top = self.top.clamp((index + 1).saturating_sub(self.layout.page), index);
        }
        self.top = self.top.min(self.session.row_count().saturating_sub(self.layout.page));
        self.session.need(self.top + self.layout.page + 1);
        let branches = self.session.references().len();
        self.branches_top = self.branches_top.min(branches.saturating_sub(self.layout.page));
    }

    /// Returns whether there is something else to show.
    pub fn scroll(&mut self, lines: i32) -> bool {
        self.menu = None;
        let is_branches = self.pointer.0 < self.layout.branches;
        let top = if is_branches { &mut self.branches_top } else { &mut self.top };
        *top = top.saturating_add_signed(lines as isize);
        self.settle(false);
        true
    }

    /// The histories that can be chosen, in the order of the list.
    fn queries(&self) -> Vec<Query> {
        let references = self.session.references().iter();
        let named = references.filter(|reference| reference.kind != ReferenceKind::Head);
        std::iter::once(Query::All).chain(named.map(|reference| Query::Reference(reference.name.clone()))).collect()
    }

    fn choose(&mut self, index: usize) {
        if let Some(query) = self.queries().into_iter().nth(index) {
            self.session.choose(query);
            self.top = 0;
            self.settle(false);
        }
    }

    fn run(&mut self, action: Action) {
        match actions::run(action, &mut self.session) {
            Some(Effect::Search) => self.writing = Writing::Filter,
            Some(Effect::ClearFilter) => self.filter.clear(),
            Some(effect) => self.effects.push(effect),
            None => {}
        }
        self.settle(true);
    }

    /// Returns whether it was one of the panel's.
    pub fn key(&mut self, key: &KeyInput) -> bool {
        if key.ctrl || key.alt || key.meta {
            return false;
        }
        let name = key.key.as_deref().or(key.text.as_deref()).unwrap_or("");
        if self.menu.is_some() {
            self.key_in_menu(name);
            return true;
        }
        if name == "Tab" {
            self.writing = match self.writing {
                Writing::Commits if self.layout.branches > 0 => Writing::Branches,
                _ => Writing::Commits,
            };
            return true;
        }
        match self.writing {
            Writing::Filter => self.key_in_filter(key, name),
            Writing::Branches => self.key_in_branches(name) || self.key_of_action(name),
            Writing::Commits => self.key_in_commits(name) || self.key_of_action(name),
        }
    }

    fn key_of_action(&mut self, name: &str) -> bool {
        let action = actions::of_key(name);
        if let Some(action) = action {
            self.run(action);
        }
        action.is_some()
    }

    fn key_in_filter(&mut self, key: &KeyInput, name: &str) -> bool {
        match name {
            "Enter" | "ArrowDown" => {
                self.writing = Writing::Commits;
                return true;
            }
            "Escape" => {
                self.filter.clear();
                self.writing = Writing::Commits;
            }
            "Backspace" => {
                self.filter.pop();
            }
            _ => match &key.text {
                Some(text) => self.filter.extend(text.chars().filter(|letter| !letter.is_control())),
                None => return false,
            },
        }
        self.session.set_filter(self.filter.clone());
        self.settle(true);
        true
    }

    fn key_in_branches(&mut self, name: &str) -> bool {
        let queries = self.queries();
        let at = queries.iter().position(|query| query == self.session.query()).unwrap_or(0);
        let to = match name {
            "ArrowUp" => at.saturating_sub(1),
            "ArrowDown" => (at + 1).min(queries.len() - 1),
            "Home" => 0,
            "End" => queries.len() - 1,
            "ArrowRight" | "Enter" => {
                self.writing = Writing::Commits;
                return true;
            }
            _ => return false,
        };
        self.branches_top = self.branches_top.clamp((to + 1).saturating_sub(self.layout.page), to);
        self.choose(to);
        true
    }

    fn key_in_commits(&mut self, name: &str) -> bool {
        let at = self.session.selected_index().unwrap_or(0);
        let last = self.session.row_count().saturating_sub(1);
        let page = self.layout.page;
        self.session.select_index(match name {
            "ArrowUp" | "k" => at.saturating_sub(1),
            "ArrowDown" | "j" => (at + 1).min(last),
            "PageUp" => at.saturating_sub(page),
            "PageDown" => (at + page).min(last),
            "Home" | "g" => 0,
            "End" | "G" => last,
            _ => return false,
        });
        self.settle(true);
        true
    }

    fn key_in_menu(&mut self, name: &str) {
        let Some(menu) = &mut self.menu else { return };
        let last = menu.actions.len().saturating_sub(1);
        match name {
            "ArrowDown" => menu.at = Some(menu.at.map_or(0, |at| (at + 1).min(last))),
            "ArrowUp" => menu.at = Some(menu.at.map_or(last, |at| at.saturating_sub(1))),
            "Enter" => self.run_in_menu(),
            "Escape" => self.menu = None,
            _ => {}
        }
    }

    fn run_in_menu(&mut self) {
        let Some(menu) = self.menu.take() else { return };
        if let Some(action) = menu.at.and_then(|at| menu.actions.get(at)) {
            self.run(*action);
        }
    }

    /// Returns whether there is something else to show.
    pub fn mouse(&mut self, mouse: &MouseInput, now: Duration) -> bool {
        self.pointer = (mouse.x as i32, mouse.y as i32);
        let holds = mouse.holds_left();
        let on_branches = self.branches_bar.pointer(mouse.x, mouse.y, holds);
        let on_commits = self.commits_bar.pointer(mouse.x, mouse.y, holds);
        if let Some(first) = on_branches {
            self.branches_top = first;
        }
        if let Some(first) = on_commits {
            self.top = first;
        }
        if on_branches.is_some() || on_commits.is_some() {
            self.menu = None;
            self.settle(false);
            return true;
        }
        let zone = self.layout.zone(self.pointer, self.menu.as_ref().map(|menu| menu.place));
        match (mouse.action, mouse.button) {
            (MouseAction::Move, _) => self.hover(zone),
            (MouseAction::Press, Some(MouseButton::Left)) => {
                self.press(zone, now);
                true
            }
            (MouseAction::Press, Some(MouseButton::Right)) => {
                self.menu = None;
                if let Zone::Row(row) = self.layout.zone(self.pointer, None) {
                    self.writing = Writing::Commits;
                    self.session.select_index(self.top + row);
                    self.menu_asked = Some(self.pointer);
                }
                true
            }
            _ => false,
        }
    }

    fn hover(&mut self, zone: Zone) -> bool {
        let Some(menu) = &mut self.menu else { return false };
        let at = if let Zone::Menu(row) = zone { Some(row) } else { None };
        std::mem::replace(&mut menu.at, at) != at
    }

    fn press(&mut self, zone: Zone, now: Duration) {
        let last_press = self.last_press.take();
        if let Some(menu) = &mut self.menu {
            menu.at = if let Zone::Menu(row) = zone { Some(row) } else { None };
            self.run_in_menu();
            return;
        }
        match zone {
            Zone::Filter => self.writing = Writing::Filter,
            Zone::Branch(row) => {
                self.writing = Writing::Branches;
                self.choose(self.branches_top + row);
            }
            Zone::Row(row) => {
                self.writing = Writing::Commits;
                let Some(pressed) = self.session.row(self.top + row).map(|row| selected_by(&row)) else { return };
                self.session.select_index(self.top + row);
                let is_double = last_press
                    .is_some_and(|(selected, at)| selected == pressed && now.saturating_sub(at) < DOUBLE_CLICK);
                if is_double {
                    self.run(Action::Show);
                } else {
                    self.last_press = Some((pressed, now));
                }
            }
            Zone::Menu(_) | Zone::Nothing => {}
        }
    }

    /// Where the filter is written, if it is being written.
    pub fn text_area(&self) -> Option<TextArea> {
        (self.writing == Writing::Filter).then(|| TextArea {
            x: self.layout.branches,
            y: 0,
            width: (self.layout.width - self.layout.branches).max(1) as u32,
            height: self.layout.top.max(1) as u32,
        })
    }
}
