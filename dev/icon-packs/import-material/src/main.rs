//! Writes `pack.toml`, `names.toml` and `drawings.bin` from the package of
//! Material Icon Theme. The format is in `icon-packs/README.md`.

mod drawing;
mod light;

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::Path;

/// From a drawing to the names that have it.
type Names = BTreeMap<String, BTreeSet<String>>;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [package, pack, version] = &arguments[..] else { return Err("usage: PACKAGE PACK VERSION".into()) };
    let (package, pack) = (Path::new(package), Path::new(pack));
    let manifest: Value = serde_json::from_slice(&std::fs::read(package.join("dist/material-icons.json"))?)?;

    let mut drawings = BTreeMap::new();
    for (name, definition) in manifest["iconDefinitions"].as_object().ok_or("no icons")? {
        let path = package.join("dist").join(definition["iconPath"].as_str().ok_or("no path")?);
        let drawing = drawing::encode(&std::fs::read(&path)?).map_err(|error| format!("{name}: {error}"))?;
        // What is open is called `-open` at the end, also in light.
        let name = match name.strip_suffix("-open_light") {
            Some(folder) => format!("{folder}_light-open"),
            None => name.clone(),
        };
        drawings.insert(name, drawing);
    }
    std::fs::write(pack.join("drawings.bin"), drawing::pack(&drawings)?)?;

    let default = |key: &str| manifest[key].as_str().ok_or(format!("no {key}"));
    std::fs::write(
        pack.join("pack.toml"),
        format!(
            "# Written by dev/icon-packs/import-material.\n\
             name = \"Material Icon Theme\"\nversion = {version:?}\nlicense = \"MIT\"\n\
             source = \"https://github.com/material-extensions/vscode-material-icon-theme\"\n\n\
             [default]\nfile = {:?}\nfolder = {:?}\nscript = \"console\"\n",
            default("file")?,
            default("folder")?
        ),
    )?;

    let mut text = String::from("# Written by dev/icon-packs/import-material.\n");
    for (section, names) in [
        ("files", names(&manifest["fileNames"])),
        ("extensions", names(&manifest["fileExtensions"])),
        ("folders", folder_names(&manifest["folderNames"])),
        ("light.files", names(&manifest["light"]["fileNames"])),
        ("light.extensions", names(&manifest["light"]["fileExtensions"])),
        ("light.folders", folder_names(&manifest["light"]["folderNames"])),
    ] {
        text += &format!("\n[{section}]\n");
        for (drawing, names) in names {
            // As they are written in TOML too.
            text += &format!("{drawing:?} = {:?}\n", names.iter().collect::<Vec<_>>());
        }
    }
    std::fs::write(pack.join("names.toml"), text)?;
    println!("{} drawings", drawings.len());
    Ok(())
}

/// Those with a folder (`.config/release`) are left out: only names are looked at.
fn names(table: &Value) -> Names {
    let mut names = Names::new();
    for (name, drawing) in table.as_object().into_iter().flatten().filter(|(name, _)| !name.contains('/')) {
        let drawing = drawing.as_str().expect("the name of a drawing");
        names.entry(drawing.into()).or_default().insert(name.to_lowercase());
    }
    names
}

/// Each comes as `x`, `.x`, `_x`, `-x` and `__x__`: only what is not said by
/// another is kept.
fn folder_names(table: &Value) -> Names {
    let mut names = names(table);
    for names in names.values_mut() {
        let all = names.clone();
        names.retain(|name| {
            let bare = name.trim_start_matches(['.', '_', '-']).trim_end_matches('_');
            bare == name || !all.contains(bare)
        });
    }
    names
}
