//! Checks that the names declared in the code are words, not abbreviations:
//! every identifier is split at `_`, and none of its words may be one of
//! [`ABBREVIATIONS`] or, unless allowed, two letters or fewer. Clippy's
//! `min_ident_chars` catches whole names that are too short; this catches
//! the parts of longer ones (`cell_w`, `pane_bg`) and the usual
//! abbreviations (`buf`, `msg`). Names that follow a `.` or a `::` belong to
//! someone else's interface (`std::env::args`, `.len()`) and are not checked,
//! nor are macros or the few names in [`FOREIGN`].

use std::path::{Path, PathBuf};

/// Words that are abbreviations of a word that should be written whole.
const ABBREVIATIONS: &[&str] = &[
    "adv", "arg", "argv", "bg", "buf", "cfg", "cmd", "col", "cols", "conn", "conns", "cov", "ctx", "cur", "cwd", "dir",
    "dst", "err", "exe", "fg", "idx", "img", "len", "mods", "msg", "num", "opt", "opts", "pad", "pal", "pos", "px",
    "req", "sel", "src", "tmp", "tpl", "wtxt",
];

/// Names of the language and the standard library, which are not ours.
const FOREIGN: &[&str] = &["Err", "cfg", "c_void", "target_os"];

/// Names of someone else's interface that this check cannot tell apart from
/// our own, by file: the fields of portable-pty's `PtySize` and of CEF's
/// `Settings`, and a constant of Windows.
const FOREIGN_IN_FILE: &[(&str, &str)] = &[
    ("programs/terminal-panel/src/pty.rs", "cols"),
    ("programs/web-engine-cef/src/lib.rs", "resources_dir_path"),
    ("programs/web-engine-cef/src/lib.rs", "locales_dir_path"),
    ("programs/web-panel/src/launching/windows.rs", "SW_SHOWNORMAL"),
];

/// Words of two letters or fewer that are words, coordinates or numbers.
const SHORT_WORDS: &[&str] = &[
    "a", "an", "as", "at", "be", "by", "do", "go", "id", "if", "in", "io", "is", "it", "me", "my", "no", "of", "ok",
    "on", "or", "so", "to", "up", "we", "x", "y", "z",
    // The prefix of the C bridge to libghostty-vt (`vt/shim.c`), whose
    // symbols the Rust side must name as they are.
    "mz",
];

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("a readable folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// The code without comments, strings and characters, each replaced by
/// spaces so that lines and columns stay where they were.
fn code_only(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut code = String::with_capacity(text.len());
    let mut index = 0;
    let blank = |character: char| if character == '\n' { '\n' } else { ' ' };
    while index < characters.len() {
        let rest = &characters[index..];
        let end = if rest.starts_with(&['/', '/']) {
            index + rest.iter().position(|&character| character == '\n').unwrap_or(rest.len())
        } else if rest.starts_with(&['r', '#', '"']) {
            let closing = (3..rest.len()).find(|&at| rest[at] == '"' && rest.get(at + 1) == Some(&'#'));
            index + closing.map_or(rest.len(), |at| at + 2)
        } else if rest[0] == '"' {
            let mut at = 1;
            while at < rest.len() && rest[at] != '"' {
                at += if rest[at] == '\\' { 2 } else { 1 };
            }
            index + at + 1
        } else if rest[0] == '\'' && (rest.get(2) == Some(&'\'') || rest.get(1) == Some(&'\\')) {
            let closing = (2..rest.len()).find(|&at| rest[at] == '\'').unwrap_or(rest.len() - 1);
            index + closing + 1
        } else {
            code.push(rest[0]);
            index += 1;
            continue;
        };
        let end = end.min(characters.len());
        code.extend(characters[index..end].iter().map(|&character| blank(character)));
        index = end;
    }
    code
}

/// The names in `code` that are not after `.` or `::`, with their line.
fn own_names(code: &str) -> Vec<(usize, String)> {
    let mut names = Vec::new();
    for (line_index, line) in code.lines().enumerate() {
        let characters: Vec<char> = line.chars().collect();
        let mut index = 0;
        while index < characters.len() {
            let character = characters[index];
            if character.is_alphabetic() || character == '_' {
                let start = index;
                while index < characters.len() && (characters[index].is_alphanumeric() || characters[index] == '_') {
                    index += 1;
                }
                let before = &characters[..start];
                let name: String = characters[start..index].iter().collect();
                let is_macro = characters.get(index) == Some(&'!');
                let foreign = before.ends_with(&['.'])
                    || before.ends_with(&[':', ':'])
                    || is_macro
                    || FOREIGN.contains(&name.as_str());
                if !foreign {
                    names.push((line_index + 1, name));
                }
            } else if character.is_ascii_digit() {
                // A number, with its suffix (`0u32`, `1e3`, `0x1f`).
                while index < characters.len() && (characters[index].is_alphanumeric() || characters[index] == '_') {
                    index += 1;
                }
            } else {
                index += 1;
            }
        }
    }
    names
}

fn bad_word(word: &str) -> bool {
    let lower = word.to_lowercase();
    if ABBREVIATIONS.contains(&lower.as_str()) {
        return true;
    }
    let is_number_type =
        lower.len() >= 2 && matches!(&lower[..1], "u" | "i" | "f") && lower[1..].parse::<u32>().is_ok();
    lower.chars().count() <= 2 && !SHORT_WORDS.contains(&lower.as_str()) && !is_number_type
}

#[test]
fn names_are_words() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder");
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a readable file");
        let place_of_file = file.strip_prefix(crates).unwrap_or(&file).to_string_lossy().into_owned();
        for (line, name) in own_names(&code_only(&text)) {
            if FOREIGN_IN_FILE.contains(&(place_of_file.as_str(), name.as_str())) {
                continue;
            }
            let words: Vec<&str> = name.split('_').filter(|word| !word.is_empty()).collect();
            // A single short word is clippy's (`min_ident_chars`).
            if words.len() > 1 || ABBREVIATIONS.contains(&name.to_lowercase().as_str()) {
                if let Some(word) = words.iter().find(|word| bad_word(word)) {
                    found.push(format!("{place_of_file}:{line}: `{name}` ({word})"));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    assert!(found.is_empty(), "names that are not words:\n{}", found.join("\n"));
}

#[test]
fn the_check_sees_what_it_should() {
    let code = code_only("let cell_w = 1; // pane_bg\nlet text = \"msg\"; std::env::args(); x.len();");
    let names: Vec<String> = own_names(&code).into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["let", "cell_w", "let", "text", "std", "x"]);
    assert!(bad_word("w") && bad_word("msg") && !bad_word("u32") && !bad_word("of"));
}
