//! The menu of a point of a page: what it offers, by what is there.

/// What is at the point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// In pixels of the page.
    pub x: i32,
    pub y: i32,
    /// Empty if there is none. A link is one that can be opened.
    pub link: String,
    pub image: String,
    /// The address of who has them.
    pub from: String,
    pub has_selection: bool,
    pub editable: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    OpenLink,
    OpenLinkOutside,
    SaveLink,
    CopyLink,
    OpenImage,
    SaveImage,
    CopyImage,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Back,
    Forward,
    Reload,
    Inspect,
}

impl Item {
    pub fn label(self) -> &'static str {
        match self {
            Item::OpenLink => "Open link in a new tab",
            Item::OpenLinkOutside => "Open link in your browser",
            Item::SaveLink => "Download link",
            Item::CopyLink => "Copy link",
            Item::OpenImage => "Open image in a new tab",
            Item::SaveImage => "Download image",
            Item::CopyImage => "Copy image address",
            Item::Undo => "Undo",
            Item::Redo => "Redo",
            Item::Cut => "Cut",
            Item::Copy => "Copy",
            Item::Paste => "Paste",
            Item::SelectAll => "Select all",
            Item::Back => "Back",
            Item::Forward => "Forward",
            Item::Reload => "Reload",
            Item::Inspect => "Inspect",
        }
    }
}

/// What can be done from the page itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Around {
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub can_inspect: bool,
}

/// What is offered, in groups: each item and whether it can be chosen.
pub fn groups(place: &Place, around: Around) -> Vec<Vec<(Item, bool)>> {
    let is_web = |url: &str| url.starts_with("http://") || url.starts_with("https://");
    let mut groups = Vec::new();
    if !place.link.is_empty() {
        let mut items = vec![(Item::OpenLink, true)];
        if is_web(&place.link) {
            items.extend([(Item::OpenLinkOutside, true), (Item::SaveLink, true)]);
        }
        items.push((Item::CopyLink, true));
        groups.push(items);
    }
    if !place.image.is_empty() {
        let mut items = vec![(Item::SaveImage, true), (Item::CopyImage, true)];
        if is_web(&place.image) {
            items.insert(0, (Item::OpenImage, true));
        }
        groups.push(items);
    }
    if place.editable {
        groups.push(vec![(Item::Undo, place.can_undo), (Item::Redo, place.can_redo)]);
        groups.push(vec![
            (Item::Cut, place.has_selection),
            (Item::Copy, place.has_selection),
            (Item::Paste, true),
            (Item::SelectAll, true),
        ]);
    } else if place.has_selection {
        groups.push(vec![(Item::Copy, true)]);
    } else if groups.is_empty() {
        groups.push(vec![
            (Item::Back, around.can_go_back),
            (Item::Forward, around.can_go_forward),
            (Item::Reload, true),
            (Item::SelectAll, true),
        ]);
    }
    if around.can_inspect {
        groups.push(vec![(Item::Inspect, true)]);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(place: &Place) -> Vec<Item> {
        groups(place, Around::default()).into_iter().flatten().map(|(item, _)| item).collect()
    }

    #[test]
    fn by_what_is_there() {
        assert_eq!(offered(&Place::default()), [Item::Back, Item::Forward, Item::Reload, Item::SelectAll]);
        let link = Place { link: "https://a.b/".into(), ..Place::default() };
        assert_eq!(offered(&link), [Item::OpenLink, Item::OpenLinkOutside, Item::SaveLink, Item::CopyLink]);
        let file = Place { link: "file:///a".into(), ..Place::default() };
        assert_eq!(offered(&file), [Item::OpenLink, Item::CopyLink]);
        let image = Place { image: "data:image/png,a".into(), has_selection: true, ..Place::default() };
        assert_eq!(offered(&image), [Item::SaveImage, Item::CopyImage, Item::Copy]);
        let field = Place { editable: true, can_undo: true, ..Place::default() };
        let items: Vec<_> = groups(&field, Around::default()).into_iter().flatten().collect();
        assert!(items.contains(&(Item::Undo, true)) && items.contains(&(Item::Redo, false)));
        assert!(items.contains(&(Item::Cut, false)) && items.contains(&(Item::Paste, true)));
    }

    #[test]
    fn the_tools_are_last_if_they_can_be_opened() {
        let around = Around { can_inspect: true, ..Around::default() };
        assert_eq!(groups(&Place::default(), around).last(), Some(&vec![(Item::Inspect, true)]));
    }
}
