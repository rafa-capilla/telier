//! The tabs at the top of a pane, when there is more than one (the web's,
//! above its bar, and the terminal's): where each is, what is under a point,
//! what the pointer does on them, and painting them.

use crate::bar::Place;
use panel_toolkit::{DrawContext, MouseButton};
use pixel_canvas::{tab_close, tab_layout, Area, Canvas, Side, TabRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabPart {
    Tab(usize),
    Close(usize),
    New,
}

/// What the pointer asks of the tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    Show(usize),
    Close(usize),
    New,
}

/// A press on `part` of the tabs: what to keep until the release, and what
/// it does at once (a left press shows its tab).
pub fn pressed(part: Option<TabPart>, button: MouseButton) -> (Option<TabPart>, Option<TabAction>) {
    let action = match (part, button) {
        (Some(TabPart::Tab(index)), MouseButton::Left) => Some(TabAction::Show(index)),
        _ => None,
    };
    (part.filter(|_| button != MouseButton::Right), action)
}

/// A release on `part` after a press on `pressed`: the same part must be
/// under both, since showing a tab may have moved them.
pub fn released(pressed: Option<TabPart>, part: Option<TabPart>, button: Option<MouseButton>) -> Option<TabAction> {
    match pressed.filter(|_| pressed == part)? {
        TabPart::Close(index) => Some(TabAction::Close(index)),
        TabPart::Tab(index) if button == Some(MouseButton::Middle) => Some(TabAction::Close(index)),
        TabPart::New if button == Some(MouseButton::Left) => Some(TabAction::New),
        _ => None,
    }
}

/// A cell of the window's bars, and its padding: a tab is as high as one,
/// its padding taken in, as on the window's bars; here with no padding
/// around, one block with what they hold.
const CELL: f32 = 36.0;
const PADDING: f32 = CELL / 12.0;
/// The widest a tab is (six cells, its padding taken in) and the narrowest
/// before some are left out.
const WIDEST: f32 = 6.0 * CELL - 2.0 * PADDING;
const NARROWEST: f32 = 2.0 * CELL;
const BORDER: f32 = 2.0;
const TEXT_SIZE: f32 = 15.5;

/// Where the tabs are, in a pane of some width. Those that do not fit are
/// left out, never the one in front.
#[derive(Debug, Clone, Default)]
pub struct TabBar {
    width: i32,
    scale: f32,
    count: usize,
    front: usize,
    /// The first tab shown, where each shown is, and the `+`.
    first: usize,
    tabs: Vec<Area>,
    plus: Area,
}

impl TabBar {
    pub fn new(width: u32, scale: f32, count: usize, front: usize) -> Self {
        let mut bar = Self { width: width as i32, scale, count, front, ..Self::default() };
        if count > 1 {
            // One block with what they hold: no padding around them.
            let inside = (0, 0, bar.width, bar.height());
            // Side by side, a line between them.
            let spacing = 0;
            let room = (inside.2 - inside.3).max(1);
            let most = (room / (bar.pixels(NARROWEST) + spacing).max(1)).max(1) as usize;
            let shown = count.min(most);
            bar.first = front.saturating_sub(shown.saturating_sub(1));
            (bar.tabs, bar.plus) = tab_layout(inside, 0, shown, bar.pixels(WIDEST), spacing);
        }
        bar
    }

    fn pixels(&self, units: f32) -> i32 {
        (units * self.scale).round() as i32
    }

    pub fn height(&self) -> i32 {
        if self.count > 1 {
            self.pixels(CELL - 2.0 * PADDING)
        } else {
            0
        }
    }

    pub fn place(&self, part: TabPart) -> Option<Place> {
        let to_place = |(x, y, width, height): Area| Place { x, y, width, height };
        match part {
            TabPart::New => (self.height() > 0).then(|| to_place(self.plus)),
            TabPart::Tab(index) => self.tabs.get(index.checked_sub(self.first)?).copied().map(to_place),
            TabPart::Close(index) => self.tabs.get(index.checked_sub(self.first)?).map(|tab| to_place(tab_close(*tab))),
        }
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<TabPart> {
        let shown = self.first..self.first + self.tabs.len();
        let parts = shown.flat_map(|index| [TabPart::Close(index), TabPart::Tab(index)]);
        parts.chain([TabPart::New]).find(|part| {
            self.place(*part).is_some_and(|place| {
                let (right, bottom) = (f64::from(place.x + place.width), f64::from(place.y + place.height));
                x >= f64::from(place.x) && x < right && y >= f64::from(place.y) && y < bottom
            })
        })
    }

    /// Paints the tabs as the window's: the row in the colour of what they
    /// hold, the one in front in that of the bars.
    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext, titles: &[String], hovered: Option<TabPart>) {
        if self.height() == 0 {
            return;
        }
        let palette = context.palette;
        let shown = &titles[self.first.min(titles.len())..(self.first + self.tabs.len()).min(titles.len())];
        let tabs: Vec<(&str, Area)> = shown.iter().map(String::as_str).zip(self.tabs.iter().copied()).collect();
        let shown_index = |index: usize| index.checked_sub(self.first).filter(|index| *index < tabs.len());
        let (hovered_tab, close_hovered) = match hovered {
            Some(TabPart::Tab(index)) => (shown_index(index), false),
            Some(TabPart::Close(index)) => (shown_index(index), true),
            _ => (None, false),
        };
        let row = TabRow {
            area: (0, 0, self.width, self.height()),
            tabs: &tabs,
            front: shown_index(self.front),
            hovered: hovered_tab,
            close_hovered,
            plus: self.plus,
            plus_hovered: hovered == Some(TabPart::New),
            room: (0, 0, self.width, self.height()),
            facing: Side::Bottom,
            apart: true,
            background: palette.background,
            front_background: palette.bar,
        };
        let size = (TEXT_SIZE * self.scale).round();
        // Square: their line meets the one under them.
        canvas.tab_row(&row, (self.pixels(BORDER).max(1), 0), Some((context.font, size)), palette);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_alone_has_no_bar() {
        let bar = TabBar::new(800, 1.0, 1, 0);
        assert_eq!((bar.height(), bar.hit(5.0, 0.0), bar.place(TabPart::New)), (0, None, None));
        assert_eq!(TabBar::default().hit(0.0, 0.0), None);
    }

    #[test]
    fn what_is_under_a_point() {
        let bar = TabBar::new(800, 1.0, 2, 1);
        let at = |x: f64| bar.hit(x, 10.0);
        assert_eq!([at(5.0), at(190.0)], [Some(TabPart::Tab(0)), Some(TabPart::Close(0))]);
        assert_eq!([at(225.0), at(410.0)], [Some(TabPart::Tab(1)), Some(TabPart::Close(1))]);
        // Side by side, from the edge.
        assert_eq!([at(214.0), at(0.0), at(-1.0)], [Some(TabPart::Tab(1)), Some(TabPart::Tab(0)), None]);
        assert_eq!([at(440.0), at(470.0)], [Some(TabPart::New), None]);
        assert_eq!([bar.hit(5.0, 30.0), bar.hit(5.0, 0.0)], [None, Some(TabPart::Tab(0))]);
        assert_eq!(TabBar::new(800, 2.0, 2, 0).hit(200.0, 50.0), Some(TabPart::Tab(0)));
    }

    #[test]
    fn the_one_in_front_always_fits() {
        for width in [1, 40, 100, 300, 1000] {
            for front in 0..30 {
                let bar = TabBar::new(width, 1.0, 30, front);
                assert!(bar.place(TabPart::Tab(front)).is_some(), "{width} {front}");
                assert!(bar.first + bar.tabs.len() <= 30);
            }
        }
        assert_eq!(TabBar::new(300, 1.0, 30, 0).place(TabPart::Tab(9)), None);
    }

    #[test]
    fn what_the_pointer_does() {
        let (left, middle, right) = (MouseButton::Left, MouseButton::Middle, MouseButton::Right);
        assert_eq!(pressed(Some(TabPart::Tab(2)), left), (Some(TabPart::Tab(2)), Some(TabAction::Show(2))));
        assert_eq!(pressed(Some(TabPart::Tab(2)), right), (None, None));
        assert_eq!(pressed(Some(TabPart::Close(1)), left), (Some(TabPart::Close(1)), None));
        let close = Some(TabPart::Close(1));
        assert_eq!(released(close, close, Some(left)), Some(TabAction::Close(1)));
        assert_eq!(released(close, Some(TabPart::Tab(1)), Some(left)), None);
        let tab = Some(TabPart::Tab(0));
        assert_eq!(
            [released(tab, tab, Some(middle)), released(tab, tab, Some(left))],
            [Some(TabAction::Close(0)), None]
        );
        let new = Some(TabPart::New);
        assert_eq!([released(new, new, Some(left)), released(new, new, Some(middle))], [Some(TabAction::New), None]);
    }
}
