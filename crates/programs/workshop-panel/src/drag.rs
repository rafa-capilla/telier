//! Dragging a workspace to another project, or out of any: from where it is
//! pressed until it is let go. Pressed and let go in place, it is a click.

use crate::gallery::Home;

/// How far the pointer goes before it is a drag.
const THRESHOLD: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    /// What is saved, and which workspace of it.
    pub card: (usize, usize),
    /// Where it is now; nothing if it cannot move.
    pub home: Option<Home>,
    pressed: (f64, f64),
    pub is_moving: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LetGo {
    Click,
    Move(Home),
    Nowhere,
}

impl Drag {
    pub fn new(card: (usize, usize), home: Option<Home>, pressed: (f64, f64)) -> Self {
        Self { card, home, pressed, is_moving: false }
    }

    /// The pointer went to a point. What cannot move stays a press.
    pub fn moved(&mut self, (x, y): (f64, f64), scale: f32) {
        let distance = (x - self.pressed.0).hypot(y - self.pressed.1);
        self.is_moving |= self.home.is_some() && distance > THRESHOLD * f64::from(scale);
    }

    /// Where it would go, let go over `under`: not where it already is.
    pub fn drop_at(&self, under: Option<Home>) -> Option<Home> {
        under.filter(|under| self.is_moving && Some(*under) != self.home)
    }

    /// `is_on_it` is whether the pointer is still on what was pressed.
    pub fn let_go(&self, under: Option<Home>, is_on_it: bool) -> LetGo {
        match self.drop_at(under) {
            Some(home) => LetGo::Move(home),
            None if !self.is_moving && is_on_it => LetGo::Click,
            None => LetGo::Nowhere,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESSED: (f64, f64) = (10.0, 10.0);

    #[test]
    fn in_place_it_is_a_click() {
        let mut drag = Drag::new((0, 0), Some(Home::Project(0)), PRESSED);
        drag.moved((13.0, 12.0), 1.0);
        assert_eq!(drag.let_go(Some(Home::Loose), true), LetGo::Click);
        assert_eq!(drag.let_go(Some(Home::Loose), false), LetGo::Nowhere);
    }

    #[test]
    fn it_goes_where_it_is_not() {
        let mut drag = Drag::new((0, 0), Some(Home::Project(0)), PRESSED);
        drag.moved((40.0, 10.0), 1.0);
        // Back in place, it is still a drag.
        drag.moved(PRESSED, 1.0);
        assert_eq!(drag.let_go(Some(Home::Loose), true), LetGo::Move(Home::Loose));
        assert_eq!(drag.let_go(Some(Home::Project(1)), false), LetGo::Move(Home::Project(1)));
        assert_eq!(drag.let_go(Some(Home::Project(0)), true), LetGo::Nowhere);
        assert_eq!(drag.let_go(None, true), LetGo::Nowhere);
    }

    #[test]
    fn what_cannot_move_is_only_clicked() {
        let mut drag = Drag::new((0, 0), None, PRESSED);
        drag.moved((90.0, 90.0), 1.0);
        assert_eq!(drag.let_go(Some(Home::Loose), true), LetGo::Click);
    }
}
