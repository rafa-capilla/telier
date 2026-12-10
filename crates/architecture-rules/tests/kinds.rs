//! Checks that no code tells a kind of panel by its name: what sets a kind
//! apart (offered or not, its label, a dialog…) goes in its description,
//! `panels/<kind>.toml`, and the host reads it there (`kinds`), so that a
//! new panel is a new file and no `if` in the code. Naming a kind to open
//! it is fine; comparing a pane's kind with a name is not.

use std::path::{Path, PathBuf};

/// Where the kinds of the panes are handled.
const FOLDERS: &[&str] = &["programs/host/src", "core/workbench/src"];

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

/// Whether `code` compares a kind with a name: `kind ==` or `kind !=`
/// beside a string or a `…_KIND` constant.
fn compares_a_kind_with_a_name(code: &str) -> bool {
    let compares = ["kind ==", "kind !=", "== kind", "!= kind"].iter().any(|comparison| code.contains(comparison));
    compares && (code.contains('"') || code.contains("_KIND"))
}

#[test]
fn no_code_tells_a_kind_by_its_name() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder").to_path_buf();
    let mut broken_rules = Vec::new();
    for folder in FOLDERS {
        let mut files = Vec::new();
        rust_files(&crates.join(folder), &mut files);
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            // The tests of a crate may build panes of any kind.
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for (number, line) in code.lines().enumerate() {
                let without_comment = line.find("//").map_or(line, |start| &line[..start]);
                if compares_a_kind_with_a_name(without_comment) {
                    let relative = path.strip_prefix(&crates).unwrap_or(&path).display().to_string();
                    broken_rules.push(format!("{relative}:{}: {}", number + 1, line.trim()));
                }
            }
        }
    }
    assert!(
        broken_rules.is_empty(),
        "a kind told by its name: say it in panels/<kind>.toml and read it in kinds:\n{}",
        broken_rules.join("\n")
    );
}

#[test]
fn what_is_a_comparison_of_a_kind() {
    assert!(compares_a_kind_with_a_name("if pane.kind == SETTINGS_KIND {"));
    assert!(compares_a_kind_with_a_name("identity.kind != \"workshop\""));
    assert!(!compares_a_kind_with_a_name("open.kind == pane.kind"));
    assert!(!compares_a_kind_with_a_name("NewPane::of_kind(SETTINGS_KIND)"));
}
