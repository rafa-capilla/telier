//! Where everything goes in the workshop: a header, and under it
//! three groups, each with its title and what makes a new one: the projects, with their
//! workspaces as thumbnails, the loose workspaces and the templates. It only
//! places: drawing is apart.

use panel_toolkit::{ChoiceKind, SavedChoice};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// What the pointer can be on. What is saved goes by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    New,
    Folder,
    /// A project, with the workspace that was in front.
    Entry(usize),
    /// A workspace of something saved.
    Card(usize, usize),
    /// The ⋮ of something saved.
    Dots(usize),
}

/// Where a workspace is or can be moved to: a project, by its index, or out
/// of any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    Project(usize),
    Loose,
}

/// The title of a group.
pub struct Title {
    pub text: &'static str,
    pub area: Area,
}

/// A project.
pub struct Section {
    pub top: i32,
    pub entry: usize,
    pub heading: Area,
}

pub struct Card {
    pub entry: usize,
    pub workspace: usize,
    pub thumbnail: Area,
    /// Its name and what it has: under the thumbnail, or over it if it is
    /// not of a project.
    pub caption: Area,
    pub home: Option<Home>,
}

pub struct Gallery {
    pub header: i32,
    pub margin: i32,
    pub is_narrow: bool,
    /// What makes one of a group, at the right of its title.
    pub new: Area,
    pub folder: Area,
    pub titles: Vec<Title>,
    pub sections: Vec<Section>,
    pub cards: Vec<Card>,
    dots: Vec<(usize, Area)>,
    /// Where workspaces can be dropped.
    homes: Vec<(Home, Area)>,
    /// How tall everything is, without scrolling.
    pub content: i32,
}

impl Gallery {
    pub fn new(saved: &[SavedChoice], (width, _, scale): (u32, u32, f32)) -> Self {
        let pixels = |length: f32| (length * scale).round() as i32;
        let width = width as i32;
        let is_narrow = width < pixels(640.0);
        let margin = pixels(if is_narrow { 18.0 } else { 36.0 });
        let room = (width - 2 * margin).max(1);
        // In the middle, as wide as its longest row.
        let (margin, room) = if is_narrow {
            (margin, room)
        } else {
            let cards = |count: usize| count as i32 * pixels(196.0) + (count as i32 - 1) * pixels(20.0);
            let of_kind = |kind| saved.iter().filter(move |saved| saved.choice.kind == kind);
            let workspaces = of_kind(ChoiceKind::Project).map(|project| project.workspaces.len()).max().unwrap_or(0);
            let single = of_kind(ChoiceKind::Workspace).count().max(of_kind(ChoiceKind::Template).count());
            let longest = (pixels(200.0) + cards(workspaces.max(1))).max(cards(single.max(1))).min(room);
            ((width - longest) / 2, longest)
        };
        let header = pixels(126.0);
        let mut gallery = Self {
            header,
            margin,
            is_narrow,
            new: Area { x: 0, y: 0, width: 0, height: 0 },
            folder: Area { x: 0, y: 0, width: 0, height: 0 },
            titles: Vec::new(),
            sections: Vec::new(),
            cards: Vec::new(),
            dots: Vec::new(),
            homes: Vec::new(),
            content: header,
        };
        let of_kind = |kind| (0..saved.len()).filter(move |index| saved[*index].choice.kind == kind);
        let projects: Vec<_> = of_kind(ChoiceKind::Project).collect();
        gallery.title("Projects", room, scale);
        gallery.folder = gallery.title_button(scale);
        for entry in projects {
            gallery.project(entry, saved[entry].workspaces.len(), room, scale);
        }
        let loose: Vec<_> = of_kind(ChoiceKind::Workspace).collect();
        let top = gallery.content;
        gallery.title("No project", room, scale);
        gallery.new = gallery.title_button(scale);
        gallery.single_cards(&loose, Some(Home::Loose), room, scale);
        let area = Area { x: margin, y: top, width: room, height: gallery.content - top };
        gallery.homes.push((Home::Loose, area));
        let templates: Vec<_> = of_kind(ChoiceKind::Template).collect();
        if !templates.is_empty() {
            gallery.title("Templates", room, scale);
            gallery.single_cards(&templates, None, room, scale);
        }
        gallery
    }

    fn title(&mut self, text: &'static str, room: i32, scale: f32) {
        let height = (44.0 * scale).round() as i32;
        self.titles.push(Title { text, area: Area { x: self.margin, y: self.content, width: room, height } });
        self.content += height;
    }

    /// Where a button goes, at the right of the last title.
    fn title_button(&self, scale: f32) -> Area {
        let pixels = |length: f32| (length * scale).round() as i32;
        let row = self.titles.last().map_or(Area { x: 0, y: 0, width: 0, height: 0 }, |title| title.area);
        let (width, height) = (pixels(140.0).min(row.width), pixels(28.0));
        Area { x: row.x + row.width - width, y: row.y + (row.height - height) / 2, width, height }
    }

    /// The gap between thumbnails and their width, in `room`.
    fn card_sizes(&self, room: i32, scale: f32) -> (i32, i32) {
        let pixels = |length: f32| (length * scale).round() as i32;
        let gap = pixels(if self.is_narrow { 12.0 } else { 20.0 });
        let width = if self.is_narrow { (room - gap) / 2 } else { pixels(196.0).min(room) };
        (gap, width.max(1))
    }

    /// A project: its name, and its workspaces at its right, or under it.
    fn project(&mut self, entry: usize, workspaces: usize, room: i32, scale: f32) {
        let pixels = |length: f32| (length * scale).round() as i32;
        let (top, inset, dots_width) = (self.content, pixels(18.0), pixels(24.0));
        let side = if self.is_narrow { room } else { pixels(184.0) };
        let heading_height = pixels(if self.is_narrow { 40.0 } else { 58.0 });
        let heading = Area { x: self.margin, y: top + inset, width: side - dots_width, height: heading_height };
        let x = heading.x + heading.width;
        self.dots.push((entry, Area { x, y: heading.y, width: dots_width, height: pixels(24.0) }));
        self.sections.push(Section { top, entry, heading });
        let (left, cards_room, cards_top) = if self.is_narrow {
            (self.margin, room, heading.y + heading_height + pixels(6.0))
        } else {
            let offset = side + pixels(16.0);
            (self.margin + offset, room - offset, heading.y)
        };
        let (gap, width) = self.card_sizes(cards_room, scale);
        let (height, caption) = ((width as f32 * 0.58) as i32, pixels(26.0));
        let columns = ((cards_room + gap) / (width + gap)).max(1);
        let row_step = height + caption + pixels(10.0);
        for workspace in 0..workspaces {
            let (column, row) = (workspace as i32 % columns, workspace as i32 / columns);
            let thumbnail = Area { x: left + column * (width + gap), y: cards_top + row * row_step, width, height };
            let caption = Area { y: thumbnail.y + height, height: caption, ..thumbnail };
            self.cards.push(Card { entry, workspace, thumbnail, caption, home: Some(Home::Project(entry)) });
        }
        let rows = (workspaces as i32 + columns - 1) / columns;
        self.content = (cards_top + rows * row_step).max(heading.y + heading_height) + pixels(8.0);
        let area = Area { x: self.margin, y: top, width: room, height: self.content - top };
        self.homes.push((Home::Project(entry), area));
    }

    /// What has a single workspace: its name and its folder go over its
    /// thumbnail.
    fn single_cards(&mut self, entries: &[usize], home: Option<Home>, room: i32, scale: f32) {
        let pixels = |length: f32| (length * scale).round() as i32;
        let (gap, width) = self.card_sizes(room, scale);
        let (height, above, dots_width) = ((width as f32 * 0.58) as i32, pixels(46.0), pixels(24.0));
        let columns = ((room + gap) / (width + gap)).max(1);
        let row_step = above + height + pixels(16.0);
        let top = self.content + pixels(18.0);
        for (place, entry) in entries.iter().copied().enumerate() {
            let (column, row) = (place as i32 % columns, place as i32 / columns);
            let (x, y) = (self.margin + column * (width + gap), top + row * row_step);
            let caption = Area { x, y, width: width - dots_width, height: above };
            self.dots.push((entry, Area { x: x + caption.width, y, width: dots_width, height: pixels(28.0) }));
            let thumbnail = Area { x, y: y + above, width, height };
            self.cards.push(Card { entry, workspace: 0, thumbnail, caption, home });
        }
        let rows = (entries.len() as i32 + columns - 1) / columns;
        self.content = top + rows * row_step + pixels(8.0);
    }

    pub fn dots(&self) -> &[(usize, Area)] {
        &self.dots
    }

    pub fn dots_of(&self, entry: usize) -> Option<Area> {
        self.dots.iter().find(|(index, _)| *index == entry).map(|(_, area)| *area)
    }

    pub fn home_of(&self, entry: usize, workspace: usize) -> Option<Home> {
        self.cards.iter().find(|card| (card.entry, card.workspace) == (entry, workspace))?.home
    }

    pub fn area_of(&self, home: Home) -> Option<Area> {
        self.homes.iter().find(|(other, _)| *other == home).map(|(_, area)| *area)
    }

    /// Where a workspace let go at a point of the panel goes.
    pub fn home_at(&self, x: f64, y: f64, scrolled: i32) -> Option<Home> {
        let (x, y) = (x as i32, y as i32);
        if y < self.header {
            return None;
        }
        self.homes.iter().find(|(_, area)| area.contains(x, y + scrolled)).map(|(home, _)| *home)
    }

    /// The most it can be scrolled in a panel `height` tall.
    pub fn most_scrolled(&self, height: u32) -> i32 {
        (self.content - height as i32).max(0)
    }

    /// What there is at a point of the panel, scrolled by `scrolled`.
    pub fn target(&self, x: f64, y: f64, scrolled: i32) -> Option<Target> {
        let (x, y) = (x as i32, y as i32);
        if y < self.header {
            return None;
        }
        let y = y + scrolled;
        let buttons = [(self.new, Target::New), (self.folder, Target::Folder)];
        if let Some((_, target)) = buttons.into_iter().find(|(area, _)| area.contains(x, y)) {
            return Some(target);
        }
        if let Some((entry, _)) = self.dots.iter().find(|(_, area)| area.contains(x, y)) {
            return Some(Target::Dots(*entry));
        }
        let card = self.cards.iter().find(|card| card.thumbnail.contains(x, y) || card.caption.contains(x, y));
        if let Some(card) = card {
            return Some(Target::Card(card.entry, card.workspace));
        }
        let section = self.sections.iter().find(|section| section.heading.contains(x, y));
        section.map(|section| Target::Entry(section.entry))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use panel_toolkit::{OpenChoice, WorkspacePreview};

    fn saved(name: &str, kind: ChoiceKind, workspaces: usize) -> SavedChoice {
        let workspace = WorkspacePreview { name: "main".into(), panes: vec![] };
        let choice = OpenChoice { name: name.into(), kind };
        SavedChoice { choice, folder: None, workspaces: vec![workspace; workspaces] }
    }

    fn listed() -> Vec<SavedChoice> {
        let kinds = [(ChoiceKind::Project, 3), (ChoiceKind::Project, 0), (ChoiceKind::Workspace, 1)];
        // A template that cannot be read has no workspace, and is shown too.
        let all = kinds.into_iter().chain([(ChoiceKind::Template, 0)]);
        all.map(|(kind, workspaces)| saved("a", kind, workspaces)).collect()
    }

    fn middle(area: Area) -> (f64, f64) {
        (f64::from(area.x + area.width / 2), f64::from(area.y + area.height / 2))
    }

    #[test]
    fn everything_is_found_where_it_is_in_any_width() {
        for slot in [(1200, 800, 1.0), (420, 800, 1.0), (700, 800, 1.5), (1, 1, 1.0)] {
            let gallery = Gallery::new(&listed(), slot);
            assert_eq!((gallery.sections.len(), gallery.cards.len(), gallery.dots.len()), (2, 5, 4));
            if slot.0 == 1 {
                continue;
            }
            let at = |area| {
                let (x, y) = middle(area);
                gallery.target(x, y, 0)
            };
            assert_eq!((at(gallery.new), at(gallery.folder)), (Some(Target::New), Some(Target::Folder)));
            for card in &gallery.cards {
                assert_eq!(at(card.thumbnail), Some(Target::Card(card.entry, card.workspace)));
                assert!(card.thumbnail.x + card.thumbnail.width <= slot.0 as i32 - gallery.margin);
            }
            for (entry, area) in gallery.dots() {
                assert_eq!(at(*area), Some(Target::Dots(*entry)));
            }
            assert_eq!(at(gallery.sections[1].heading), Some(Target::Entry(1)));
            assert!(gallery
                .titles
                .iter()
                .all(|title| gallery.target(f64::from(title.area.x), middle(title.area).1, 0).is_none()));
            let titles: Vec<_> = gallery.titles.iter().map(|title| title.text).collect();
            assert_eq!(titles, ["Projects", "No project", "Templates"]);
        }
    }

    #[test]
    fn scrolled_the_header_stays() {
        let gallery = Gallery::new(&listed(), (1200, 400, 1.0));
        let most = gallery.most_scrolled(400);
        assert!(most > 0 && gallery.most_scrolled(5000) == 0);
        let (x, _) = middle(gallery.folder);
        assert_eq!(gallery.target(x, f64::from(gallery.header - 1), most), None);
        let last = gallery.cards.last().unwrap();
        let (x, y) = middle(last.thumbnail);
        assert_eq!(gallery.target(x, y - f64::from(most), most), Some(Target::Card(3, 0)));
    }

    #[test]
    fn each_workspace_is_in_its_home() {
        for slot in [(1200, 800, 1.0), (420, 800, 1.0)] {
            let gallery = Gallery::new(&listed(), slot);
            for card in &gallery.cards {
                let (x, y) = middle(card.thumbnail);
                assert_eq!(gallery.home_at(x, y, 0), card.home);
                assert_eq!(gallery.home_of(card.entry, card.workspace), card.home);
            }
            let homes: Vec<_> = gallery.homes.iter().map(|(home, _)| *home).collect();
            assert_eq!(homes, [Home::Project(0), Home::Project(1), Home::Loose]);
        }
    }

    #[test]
    fn with_no_loose_workspace_there_is_where_to_drop_one() {
        let gallery = Gallery::new(&listed()[..1], (1200, 800, 1.0));
        let (x, y) = middle(gallery.area_of(Home::Loose).unwrap());
        assert_eq!(gallery.home_at(x, y, 0), Some(Home::Loose));
        let (x, y) = middle(gallery.new);
        assert_eq!(gallery.target(x, y, 0), Some(Target::New));
        // Also with nothing saved.
        assert_eq!(Gallery::new(&[], (1200, 800, 1.0)).titles.len(), 2);
    }
}
