//! Checks that what only exists on some systems stays in the adapters of
//! `architecture_rules::PLATFORM_FILES`, so that another system is another
//! implementation in those files and nothing else changes.

use architecture_rules::{PLATFORM_FILES, PLATFORM_MARKERS};
use std::path::{Path, PathBuf};

fn crates_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder").to_path_buf()
}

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

/// The line without its comment, if any. Good enough for code: a `//`
/// inside a string cuts it short, which can only miss a marker after it.
fn without_comment(line: &str) -> &str {
    line.find("//").map_or(line, |start| &line[..start])
}

#[test]
fn platform_code_stays_in_its_adapters() {
    let crates = crates_folder();
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut broken_rules = Vec::new();
    for path in files {
        let relative = path.strip_prefix(&crates).expect("inside crates").to_string_lossy().replace('\\', "/");
        if relative.starts_with("architecture-rules/") || PLATFORM_FILES.iter().any(|(file, _)| *file == relative) {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for (number, line) in text.lines().enumerate() {
            let code = without_comment(line);
            for marker in PLATFORM_MARKERS.iter().filter(|marker| code.contains(*marker)) {
                broken_rules.push(format!("{relative}:{}: {marker}", number + 1));
            }
        }
    }
    assert!(
        broken_rules.is_empty(),
        "what only exists on some systems, outside its adapters (architecture_rules::PLATFORM_FILES):\n{}",
        broken_rules.join("\n")
    );
}

#[test]
fn every_platform_file_exists() {
    let crates = crates_folder();
    for (file, _) in PLATFORM_FILES {
        assert!(crates.join(file).is_file(), "{file} is in PLATFORM_FILES but does not exist");
    }
}
