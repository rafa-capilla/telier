//! Where each thing is, and what is at each place.

/// Where things are, in pixels, as last painted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Layout {
    /// The width of the branches at the left; 0 when they do not fit.
    pub branches: i32,
    /// The height of the bar of the filter.
    pub top: i32,
    pub row_height: i32,
    /// The rows that fit whole.
    pub page: usize,
    pub width: i32,
    pub height: i32,
}

/// The menu, where it was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuPlace {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// A row of the menu.
    Menu(usize),
    Filter,
    /// A row of the branches, counted from the first in sight.
    Branch(usize),
    /// A row of the commits, counted from the first in sight.
    Row(usize),
    Nothing,
}

impl Layout {
    /// The menu whole in sight, as near as it can be to where it was asked.
    pub fn menu_at(&self, (x, y): (i32, i32), width: i32, rows: usize) -> MenuPlace {
        let height = rows as i32 * self.row_height;
        MenuPlace { x: x.min(self.width - width).max(0), y: y.min(self.height - height).max(0), width, rows }
    }

    pub fn zone(&self, (x, y): (i32, i32), menu: Option<MenuPlace>) -> Zone {
        let row_height = self.row_height.max(1);
        if let Some(menu) = menu {
            let row = (y - menu.y).div_euclid(row_height);
            let is_inside = (menu.x..menu.x + menu.width).contains(&x) && (0..menu.rows as i32).contains(&row);
            return if is_inside { Zone::Menu(row as usize) } else { Zone::Nothing };
        }
        if !(0..self.width).contains(&x) || y < 0 {
            return Zone::Nothing;
        }
        let row = (y - self.top).div_euclid(row_height);
        if x < self.branches {
            return if row < 0 { Zone::Nothing } else { Zone::Branch(row as usize) };
        }
        if row < 0 {
            Zone::Filter
        } else if row as usize <= self.page {
            Zone::Row(row as usize)
        } else {
            Zone::Nothing
        }
    }
}
