//! The packs of icons: which there are, and opening the one of the
//! configuration (`[icons] pack`).

mod builtin;
mod folder;

use file_icons::{Icons, PackIcons};
use folder::PackFiles;

/// The packs, by name; the first is the one used if none is asked for.
const PACKS: &[(&str, Option<PackFiles>)] =
    &[("material-quiet", Some(builtin::MATERIAL_QUIET)), ("material", Some(builtin::MATERIAL)), ("none", None)];

/// What paints the icons; `None` when there are to be none, or the pack
/// cannot be read (then it says why).
pub fn open(wanted: Option<&str>) -> Option<Box<dyn Icons>> {
    let (name, files, why) = settings::pieces::choose("icon pack", PACKS, wanted);
    if let Some(why) = why {
        eprintln!("telier: {why}");
    }
    match folder::read(files.as_ref()?) {
        Ok((names, drawings)) => Some(Box::new(PackIcons::new(names, drawings))),
        Err(error) => {
            eprintln!("telier: the icon pack {name} cannot be read: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_unless_another_is_asked_for() {
        assert!(
            open(None).is_some()
                && open(Some("material")).is_some()
                && open(Some("material-quiet")).is_some()
                && open(Some("unknown")).is_some()
        );
        assert!(open(Some("none")).is_none());
    }
}
