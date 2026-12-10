//! Reading the files of a pack (`icon-packs/README.md`).

use file_icons::{Drawings, Names, Table};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

/// The files of the folder of a pack.
pub struct PackFiles {
    pub pack: &'static str,
    pub names: &'static str,
    pub families: &'static str,
    pub drawings: &'static [u8],
}

#[derive(Deserialize)]
struct PackDescription {
    default: DefaultDrawings,
    /// The sections of the names that are taken; all when absent.
    sections: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct DefaultDrawings {
    file: String,
    folder: String,
    /// That of the files when absent.
    script: Option<String>,
}

/// The names of each drawing.
type Section = BTreeMap<String, Vec<String>>;

#[derive(Default, Deserialize)]
#[serde(default)]
struct TableFile {
    files: Section,
    extensions: Section,
    folders: Section,
    light: LightFile,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LightFile {
    files: Section,
    extensions: Section,
    folders: Section,
}

/// What is said in the families wins.
pub fn read(files: &PackFiles) -> Result<(Names, Drawings), String> {
    let said = |error: toml::de::Error| error.to_string();
    let description: PackDescription = toml::from_str(files.pack).map_err(said)?;
    let DefaultDrawings { file, folder, script } = description.default;
    let script = script.unwrap_or_else(|| file.clone());
    let mut names = Names { file, folder, script, ..Names::default() };
    for text in [files.names, files.families] {
        let TableFile { files, extensions, folders, light } = toml::from_str(text).map_err(said)?;
        let taken = |sections: [Section; 3]| taken(description.sections.as_deref(), sections);
        add(&mut names.always, taken([files, extensions, folders]));
        add(&mut names.light, taken([light.files, light.extensions, light.folders]));
    }
    let drawings = Drawings::read(files.drawings).ok_or("its drawings are not what they should be")?;
    Ok((names, drawings))
}

/// Those of `sections` (files, extensions and folders) that are not taken
/// are left empty.
fn taken(wanted: Option<&[String]>, sections: [Section; 3]) -> [Section; 3] {
    let mut sections = sections;
    for (name, section) in ["files", "extensions", "folders"].into_iter().zip(&mut sections) {
        if wanted.is_some_and(|wanted| !wanted.iter().any(|one| one == name)) {
            section.clear();
        }
    }
    sections
}

fn add(table: &mut Table, sections: [Section; 3]) {
    let places: [&mut HashMap<String, String>; 3] = [&mut table.files, &mut table.extensions, &mut table.folders];
    for (place, section) in places.into_iter().zip(sections) {
        for (drawing, names) in section {
            place.extend(names.into_iter().map(|name| (name, drawing.clone())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::MATERIAL;

    #[test]
    fn every_drawing_that_is_named_is_there() {
        let (names, drawings) = read(&MATERIAL).expect("the pack");
        for table in [&names.always, &names.light] {
            for drawing in table.files.values().chain(table.extensions.values()).chain([&names.file, &names.script]) {
                assert!(drawings.has(drawing), "{drawing}");
            }
            for folder in table.folders.values().chain([&names.folder]) {
                assert!(drawings.has(folder) && drawings.has(&format!("{folder}-open")), "{folder}");
            }
        }
    }

    #[test]
    fn the_families_win() {
        let files = PackFiles {
            pack: "[default]\nfile = \"file\"\nfolder = \"folder\"\n",
            names: "[extensions]\nimage = [\"one\", \"two\"]\n",
            families: "[extensions]\nvideo = [\"two\"]\n",
            drawings: b"MVI1\0\0\0\0",
        };
        let (names, _) = read(&files).expect("a pack");
        let extensions = &names.always.extensions;
        assert_eq!((extensions["one"].as_str(), extensions["two"].as_str()), ("image", "video"));
        assert!(read(&PackFiles { names: "files = 3", ..files }).is_err());
    }

    #[test]
    fn only_the_sections_said() {
        let files = PackFiles {
            pack: "sections = [\"extensions\"]\n[default]\nfile = \"file\"\nfolder = \"folder\"\n",
            names: "[files]\nclaude = [\"claude.md\"]\n[extensions]\nmarkdown = [\"md\"]\n[folders]\nfolder-bin = [\"bin\"]\n[light.folders]\nfolder-bin = [\"bin\"]\n",
            families: "",
            drawings: b"MVI1\0\0\0\0",
        };
        let (names, _) = read(&files).expect("a pack");
        assert!(names.always.files.is_empty() && names.always.folders.is_empty() && names.light.folders.is_empty());
        assert_eq!(names.always.extensions["md"], "markdown");
    }
}
