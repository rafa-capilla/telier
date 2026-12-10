//! From a name to its drawing: the most specific wins.

use crate::Entry;
use color_theme::Theme;
use std::collections::HashMap;

/// The drawing of each name, all in lower case.
#[derive(Debug, Default, Clone)]
pub struct Table {
    /// By the whole name.
    pub files: HashMap<String, String>,
    /// Without the first dot: `ts`, `d.ts`.
    pub extensions: HashMap<String, String>,
    pub folders: HashMap<String, String>,
}

#[derive(Debug, Default, Clone)]
pub struct Names {
    pub always: Table,
    /// Those that are others on a light background.
    pub light: Table,
    /// What has none of its own.
    pub file: String,
    pub folder: String,
    /// What a script has without a drawing of its own.
    pub script: String,
}

impl Names {
    /// The drawing of what is shown as `entry`.
    pub fn drawing(&self, entry: &Entry, theme: Theme) -> String {
        match entry {
            Entry::File(name) => self.file_drawing(&name.to_lowercase(), theme).unwrap_or(&self.file).to_string(),
            Entry::Script(name) => self.file_drawing(&name.to_lowercase(), theme).unwrap_or(&self.script).to_string(),
            Entry::Folder { name, open } => {
                let drawing = self.folder_drawing(&name.to_lowercase(), theme);
                format!("{drawing}{}", if *open { "-open" } else { "" })
            }
        }
    }

    /// What a key has, in a part of the table: on a light background, first
    /// in what is only for it.
    fn find(&self, part: fn(&Table) -> &HashMap<String, String>, key: &str, theme: Theme) -> Option<&str> {
        let light = (theme == Theme::Light).then(|| part(&self.light).get(key)).flatten();
        light.or_else(|| part(&self.always).get(key)).map(String::as_str)
    }

    /// The whole name, and then its extensions, the longest first.
    fn file_drawing(&self, name: &str, theme: Theme) -> Option<&str> {
        let dots = name.match_indices('.').map(|(at, _)| &name[at + 1..]);
        self.find(|table| &table.files, name, theme)
            .or_else(|| dots.into_iter().find_map(|extension| self.find(|table| &table.extensions, extension, theme)))
    }

    /// The whole name, and then without what usually surrounds it (`.src`,
    /// `__tests__`).
    fn folder_drawing(&self, name: &str, theme: Theme) -> &str {
        let bare = name.trim_start_matches(['.', '_', '-']).trim_end_matches('_');
        self.find(|table| &table.folders, name, theme)
            .or_else(|| self.find(|table| &table.folders, bare, theme))
            .unwrap_or(&self.folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(name, drawing)| (name.to_string(), drawing.to_string())).collect()
    }

    fn names() -> Names {
        Names {
            always: Table {
                files: table(&[("cargo.toml", "cargo")]),
                extensions: table(&[("toml", "toml"), ("ts", "script"), ("d.ts", "types"), ("gitignore", "git")]),
                folders: table(&[("src", "sources"), (".git", "repository")]),
            },
            light: Table { extensions: table(&[("toml", "toml-light")]), ..Table::default() },
            file: "file".into(),
            folder: "folder".into(),
            script: "console".into(),
        }
    }

    #[test]
    fn the_most_specific_wins() {
        let names = names();
        let file = |name| names.drawing(&Entry::File(name), Theme::Dark);
        assert_eq!(file("Cargo.toml"), "cargo");
        assert_eq!(file("other.toml"), "toml");
        assert_eq!(file("a.d.ts"), "types");
        assert_eq!(file("a.b.TS"), "script");
        assert_eq!(file(".gitignore"), "git");
        for name in ["ts", "a.", "", ".", "a.unknown"] {
            assert_eq!(file(name), "file");
        }
    }

    #[test]
    fn a_script_without_a_drawing_of_its_own() {
        let names = names();
        let script = |name| names.drawing(&Entry::Script(name), Theme::Dark);
        assert_eq!((script("run").as_str(), script("Cargo.toml").as_str()), ("console", "cargo"));
    }

    #[test]
    fn a_folder_is_open_or_not() {
        let names = names();
        let folder = |name, open| names.drawing(&Entry::Folder { name, open }, Theme::Dark);
        assert_eq!(folder("src", false), "sources");
        assert_eq!(folder("__Src__", true), "sources-open");
        assert_eq!(folder(".git", true), "repository-open");
        assert_eq!(folder("other.toml", false), "folder");
        assert_eq!(folder("__", true), "folder-open");
    }

    #[test]
    fn some_are_others_on_light() {
        let names = names();
        let file = |name| names.drawing(&Entry::File(name), Theme::Light);
        assert_eq!((file("a.toml").as_str(), file("a.ts").as_str()), ("toml-light", "script"));
    }
}
