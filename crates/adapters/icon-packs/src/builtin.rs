//! The packs that telier brings. `material-quiet` takes the names and the
//! drawings of `material`.

use crate::folder::PackFiles;

pub const MATERIAL: PackFiles = PackFiles {
    pack: include_str!("../../../../icon-packs/material/pack.toml"),
    names: include_str!("../../../../icon-packs/material/names.toml"),
    families: include_str!("../../../../icon-packs/material/families.toml"),
    drawings: include_bytes!("../../../../icon-packs/material/drawings.bin"),
};

pub const MATERIAL_QUIET: PackFiles =
    PackFiles { pack: include_str!("../../../../icon-packs/material-quiet/pack.toml"), ..MATERIAL };
