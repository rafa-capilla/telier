//! Workshop panel: what telier shows when there is nothing open, to choose
//! what to work on. New Workspace (a terminal) and opening a folder as a
//! project, and under them the projects (recent first) with their
//! workspaces, the loose workspaces and the workspace templates, each
//! workspace as a thumbnail of its panes. On a choice it asks the host to
//! open it and closes. The ⋮ of what is saved opens its menu, to delete it.
//!
//! A workspace is dragged to another project, or out of any. A click opens what is under the pointer; the wheel moves. With
//! `--folder`, it starts choosing the folder to open. It is chosen in the
//! system's own window; where there is none, it is typed: Enter opens it and
//! Escape stops. Its keys are only for that: shortcuts come later.

mod confirm;
mod drag;
mod gallery;
mod new_project;
mod painting;
mod row_menu;

use confirm::{Answer, Confirm};
use drag::{Drag, LetGo};
use gallery::{Gallery, Home, Target};
use new_project::NewProject;
use painting::{Dragged, Shown};
use panel_protocol::ToHost;
use panel_toolkit::{
    Bus, ChoiceKind, DrawContext, IconLines, KeyInput, MouseAction, MouseButton, MouseInput, PanelApp, SavedChoice,
    SavedWorkspace, Waker,
};
use pixel_canvas::{Canvas, ScrollBar, ScrollBarPointer};
use row_menu::{Chosen, RowMenu};
use std::collections::BTreeMap;

/// How much a line of the wheel moves.
const WHEEL_STEP: f32 = 40.0;

/// What the host is asked to open `workspace` of something saved, or a
/// whole project without one.
fn opening(saved: &SavedChoice, workspace: Option<usize>) -> ToHost {
    let name = saved.choice.name.clone();
    match saved.choice.kind {
        ChoiceKind::Project => {
            let workspace = workspace.and_then(|index| saved.workspaces.get(index));
            ToHost::ProjectOpen { name, workspace: workspace.map(|workspace| workspace.name.clone()) }
        }
        ChoiceKind::Workspace | ChoiceKind::Template => ToHost::WorkspaceOpen { name },
    }
}

/// What to ask to move the workspace of `card` to `to`.
fn moving(saved: &[SavedChoice], (entry, workspace): (usize, usize), to: Home) -> Option<ToHost> {
    let from = saved.get(entry)?;
    let workspace = match from.choice.kind {
        ChoiceKind::Project => SavedWorkspace {
            project: Some(from.choice.name.clone()),
            name: from.workspaces.get(workspace)?.name.clone(),
        },
        ChoiceKind::Workspace => SavedWorkspace { project: None, name: from.choice.name.clone() },
        ChoiceKind::Template => return None,
    };
    let to = match to {
        Home::Project(entry) => Some(saved.get(entry)?.choice.name.clone()),
        Home::Loose => None,
    };
    Some(ToHost::ChoiceMove { workspace, to })
}

struct Workshop {
    saved: Vec<SavedChoice>,
    icons: BTreeMap<String, IconLines>,
    /// Whether the host said what there is: until then nothing is shown, not
    /// to change under the pointer.
    is_known: bool,
    /// Where the pointer is, if it has come.
    pointer: Option<(f64, f64)>,
    scrolled: i32,
    new_project: NewProject,
    /// Whether to choose a folder from the start.
    starts_choosing: bool,
    requests: Vec<ToHost>,
    /// A workspace pressed, which may be dragged.
    drag: Option<Drag>,
    error: Option<String>,
    quit: bool,
    menu: Option<RowMenu>,
    /// What is asked before deleting.
    confirm: Option<Confirm>,
    /// The size of the panel and its scale.
    slot: (u32, u32, f32),
    gallery: Gallery,
    /// The bar counts pixels; hidden while it is asked whether to delete.
    scroll_bar: ScrollBarPointer,
}

impl Workshop {
    fn new() -> Self {
        let slot = (0, 0, 1.0);
        Self {
            saved: Vec::new(),
            icons: BTreeMap::new(),
            is_known: false,
            pointer: None,
            scrolled: 0,
            new_project: NewProject::default(),
            starts_choosing: false,
            requests: Vec::new(),
            drag: None,
            error: None,
            quit: false,
            menu: None,
            confirm: None,
            slot,
            gallery: Gallery::new(&[], slot),
            scroll_bar: ScrollBarPointer::default(),
        }
    }

    /// Places everything again, for what there is and the size.
    fn place(&mut self) {
        self.gallery = Gallery::new(&self.saved, self.slot);
        self.scrolled = self.scrolled.clamp(0, self.gallery.most_scrolled(self.slot.1));
        self.menu = None;
        let asked = self.confirm.take();
        self.confirm = asked.map(|confirm| Confirm::new(confirm.choice, self.slot));
    }

    fn target(&self) -> Option<Target> {
        let (x, y) = self.pointer.filter(|_| self.is_known)?;
        self.gallery.target(x, y, self.scrolled)
    }

    fn open(&mut self, request: &ToHost, bus: &mut Bus) {
        bus.ask(request);
        self.quit = true;
    }

    fn choose(&mut self, target: Target, bus: &mut Bus) {
        if target != Target::Folder {
            self.new_project.stop_typing();
        }
        match target {
            Target::New => self.open(&ToHost::WorkspaceNew {}, bus),
            Target::Folder => self.new_project.choose(),
            Target::Entry(entry) => self.open(&opening(&self.saved[entry], None), bus),
            Target::Card(entry, workspace) => self.open(&opening(&self.saved[entry], Some(workspace)), bus),
            Target::Dots(entry) => {
                let Some(dots) = self.gallery.dots_of(entry) else { return };
                let corner = (dots.x + dots.width, dots.y + dots.height - self.scrolled);
                self.menu = Some(RowMenu::new(self.saved[entry].choice.clone(), corner, self.slot));
            }
        }
    }

    /// Where a workspace dragged would go.
    fn home_under_pointer(&self) -> Option<Home> {
        let (x, y) = self.pointer?;
        self.gallery.home_at(x, y, self.scrolled)
    }

    /// The pointer while a workspace is pressed.
    fn mouse_on_drag(&mut self, mut drag: Drag, mouse: &MouseInput, bus: &mut Bus) -> bool {
        drag.moved((mouse.x, mouse.y), self.slot.2);
        self.drag = Some(drag);
        if mouse.action == MouseAction::Release && mouse.button == Some(MouseButton::Left) {
            self.drag = None;
            let card = Target::Card(drag.card.0, drag.card.1);
            match drag.let_go(self.home_under_pointer(), self.target() == Some(card)) {
                LetGo::Click => self.choose(card, bus),
                LetGo::Move(home) => {
                    if let Some(request) = moving(&self.saved, drag.card, home) {
                        bus.ask(&request);
                    }
                }
                LetGo::Nowhere => {}
            }
        }
        true
    }

    /// The pointer while a menu is open.
    fn mouse_on_menu(&mut self, mouse: &MouseInput) -> bool {
        let Some(menu) = &mut self.menu else { return false };
        let is_left = mouse.button == Some(MouseButton::Left);
        match menu.mouse(mouse.x, mouse.y, mouse.action == MouseAction::Press, is_left) {
            Chosen::Nothing => {}
            Chosen::Close => self.menu = None,
            Chosen::Delete(choice) => {
                self.menu = None;
                self.confirm = Some(Confirm::new(choice, self.slot));
            }
        }
        true
    }

    /// The pointer while it is asked whether to delete.
    fn mouse_on_confirm(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        if mouse.action == MouseAction::Press && mouse.button == Some(MouseButton::Left) {
            let Some(answer) = self.confirm.as_ref().and_then(|confirm| confirm.answer(mouse.x, mouse.y)) else {
                return false;
            };
            let confirm = self.confirm.take();
            if let Some(Confirm { choice, .. }) = confirm.filter(|_| answer == Answer::Delete) {
                bus.ask(&ToHost::ChoiceDelete { choice });
            }
        }
        true
    }
}

impl PanelApp for Workshop {
    fn start(&mut self, waker: Waker) {
        self.new_project.start(waker);
        if self.starts_choosing {
            self.new_project.choose();
        }
    }

    fn wake(&mut self) -> bool {
        let (request, is_changed) = self.new_project.poll();
        self.requests.extend(request);
        is_changed
    }

    fn requests(&mut self) -> Vec<ToHost> {
        std::mem::take(&mut self.requests)
    }

    fn wants_choices(&self) -> bool {
        true
    }

    fn choices(&mut self, choices: Vec<SavedChoice>, icons: BTreeMap<String, IconLines>) -> bool {
        self.saved = choices;
        self.icons = icons;
        self.is_known = true;
        // What is dragged may be another now.
        self.drag = None;
        self.place();
        true
    }

    fn folder_taken(&mut self, error: Option<String>) -> bool {
        self.quit = error.is_none();
        self.error = error;
        true
    }

    fn choice_deleted(&mut self, error: Option<String>) -> bool {
        self.error = error;
        true
    }

    fn choice_moved(&mut self, error: Option<String>) -> bool {
        self.error = error;
        true
    }

    fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.slot = (width, height, scale);
        self.place();
    }

    fn key(&mut self, key: &KeyInput, _bus: &mut Bus) -> bool {
        self.error = None;
        if self.confirm.is_some() {
            if key.key.as_deref() == Some("Escape") {
                self.confirm = None;
            }
            return true;
        }
        if self.menu.is_some() && key.key.as_deref() == Some("Escape") {
            self.menu = None;
            return true;
        }
        if self.drag.is_some() && key.key.as_deref() == Some("Escape") {
            self.drag = None;
            return true;
        }
        if self.new_project.typed().is_some() {
            self.requests.extend(self.new_project.key(key));
            return true;
        }
        false
    }

    fn mouse(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        let before = self.target();
        self.pointer = Some((mouse.x, mouse.y));
        if !self.is_known {
            return false;
        }
        if let Some(first) = self.scroll_bar.pointer(mouse.x, mouse.y, mouse.holds_left()) {
            self.menu = None;
            let most = self.gallery.most_scrolled(self.slot.1);
            self.scrolled = i32::try_from(first).unwrap_or(i32::MAX).clamp(0, most);
            return true;
        }
        if self.confirm.is_some() {
            return self.mouse_on_confirm(mouse, bus);
        }
        if self.menu.is_some() {
            return self.mouse_on_menu(mouse);
        }
        if let Some(drag) = self.drag {
            return self.mouse_on_drag(drag, mouse, bus);
        }
        let target = self.target();
        if mouse.action == MouseAction::Press && mouse.button == Some(MouseButton::Left) {
            if let Some(target) = target {
                self.error = None;
                match target {
                    // It opens when it is let go, if it is not dragged.
                    Target::Card(entry, workspace) => {
                        let home = self.gallery.home_of(entry, workspace);
                        self.drag = Some(Drag::new((entry, workspace), home, (mouse.x, mouse.y)));
                    }
                    target => self.choose(target, bus),
                }
                return true;
            }
        }
        target != before
    }

    fn scroll(&mut self, lines: i32) -> bool {
        if self.confirm.is_some() {
            return false;
        }
        let step = (WHEEL_STEP * self.slot.2).round() as i32;
        self.menu = None;
        let most = self.gallery.most_scrolled(self.slot.1);
        self.scrolled = self.scrolled.saturating_add(lines.saturating_mul(step)).clamp(0, most);
        true
    }

    fn title(&self) -> Option<String> {
        Some("workshop".into())
    }

    fn pointer_shape(&self) -> Option<String> {
        let is_moving = self.drag.is_some_and(|drag| drag.is_moving);
        Some(if is_moving { "grabbing" } else { "default" }.into())
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        if !self.is_known {
            canvas.fill(context.palette.background);
            return;
        }
        let shown = Shown {
            saved: &self.saved,
            icons: &self.icons,
            gallery: &self.gallery,
            dragged: self.drag.filter(|drag| drag.is_moving).zip(self.pointer).map(|(drag, at)| Dragged {
                card: drag.card,
                at,
                drop: drag.drop_at(self.home_under_pointer()),
            }),
            hovered: self.target().filter(|_| {
                self.menu.is_none() && self.confirm.is_none() && self.drag.is_none_or(|drag| !drag.is_moving)
            }),
            scrolled: self.scrolled,
            folder: self.new_project.typed(),
            error: self.error.as_deref(),
        };
        shown.draw(canvas, context);
        if self.confirm.is_some() {
            self.scroll_bar.hide();
        } else {
            // Beside what scrolls, under the header.
            let (width, height) = (canvas.width as i32, canvas.height as i32);
            let (header, room) = (self.gallery.header, (10.0 * context.scale).round() as i32);
            let bar = ScrollBar {
                strip: (width - room, header, room, (height - header).max(0)),
                total: (height + self.gallery.most_scrolled(self.slot.1)) as usize,
                visible: height as usize,
                first: self.scrolled as usize,
                horizontal: false,
            };
            self.scroll_bar.paint(canvas, bar, context.palette);
        }
        if let Some(menu) = &self.menu {
            menu.draw(canvas, context);
        }
        if let Some(confirm) = &self.confirm {
            confirm.draw(canvas, context, self.pointer);
        }
    }

    fn done(&self) -> bool {
        self.quit
    }
}

fn main() -> anyhow::Result<()> {
    let mut workshop = Workshop::new();
    // `--folder`: straight to choosing the folder to open as a project.
    workshop.starts_choosing = std::env::args().any(|argument| argument == "--folder");
    panel_toolkit::run(&mut workshop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use panel_toolkit::{OpenChoice, WorkspacePreview};

    fn saved(name: &str, kind: ChoiceKind) -> SavedChoice {
        let workspaces = vec![WorkspacePreview { name: "main".into(), panes: vec![] }];
        SavedChoice { choice: OpenChoice { name: name.into(), kind }, folder: None, workspaces }
    }

    #[test]
    fn what_each_one_asks_to_open() {
        let project = saved("a", ChoiceKind::Project);
        let open =
            |workspace: Option<&str>| ToHost::ProjectOpen { name: "a".into(), workspace: workspace.map(Into::into) };
        assert_eq!((opening(&project, None), opening(&project, Some(0))), (open(None), open(Some("main"))));
        for kind in [ChoiceKind::Workspace, ChoiceKind::Template] {
            assert_eq!(opening(&saved("b", kind), Some(0)), ToHost::WorkspaceOpen { name: "b".into() });
        }
    }

    #[test]
    fn a_folder_that_cannot_be_a_project_is_told() {
        let mut workshop = Workshop::new();
        workshop.folder_taken(Some("/x is not a folder".into()));
        assert!(!workshop.done() && workshop.error.is_some());
        workshop.folder_taken(None);
        assert!(workshop.done() && workshop.error.is_none());
    }

    #[test]
    fn what_is_asked_to_move() {
        let all =
            [saved("a", ChoiceKind::Project), saved("b", ChoiceKind::Workspace), saved("c", ChoiceKind::Template)];
        let asked = |project: Option<&str>, name: &str, to: Option<&str>| {
            let workspace = SavedWorkspace { project: project.map(Into::into), name: name.into() };
            Some(ToHost::ChoiceMove { workspace, to: to.map(Into::into) })
        };
        assert_eq!(moving(&all, (0, 0), Home::Loose), asked(Some("a"), "main", None));
        // A loose one goes by its file.
        assert_eq!(moving(&all, (1, 0), Home::Project(0)), asked(None, "b", Some("a")));
        assert_eq!(moving(&all, (2, 0), Home::Project(0)), None);
        assert_eq!(moving(&all, (0, 7), Home::Loose), None);
    }

    #[test]
    fn a_pointer_that_comes_before_the_list_is_remembered() {
        let mut workshop = Workshop::new();
        workshop.resize(1200, 800, 1.0);
        let new = workshop.gallery.new;
        workshop.pointer = Some((f64::from(new.x + 1), f64::from(new.y + 1)));
        assert_eq!(workshop.target(), None);
        workshop.choices(vec![], BTreeMap::new());
        assert_eq!(workshop.target(), Some(Target::New));
    }

    #[test]
    fn the_wheel_stays_in_what_there_is() {
        let mut workshop = Workshop::new();
        workshop.resize(1200, 300, 1.0);
        workshop.choices((0..4).map(|_| saved("a", ChoiceKind::Project)).collect(), BTreeMap::new());
        workshop.scroll(1000);
        assert_eq!(workshop.scrolled, workshop.gallery.most_scrolled(300));
        workshop.scroll(-1000);
        assert_eq!(workshop.scrolled, 0);
        // With less to show, it is not left past its end.
        workshop.scroll(1000);
        workshop.choices(vec![], BTreeMap::new());
        assert_eq!(workshop.scrolled, 0);
    }
}
