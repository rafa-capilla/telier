//! Checks every crate of the workspace against the rules of
//! `architecture_rules`.

use architecture_rules::CORE_CRATES;
use std::path::{Path, PathBuf};

/// The folders of `crates/` that have crates, each a layer.
const LAYERS: &[&str] = &["core", "adapters", "programs"];

struct CrateManifest {
    name: String,
    /// The folder it is in: a layer, or `crates` itself.
    layer: String,
    dependencies: Vec<String>,
    /// Whether it builds a program: nothing may depend on it.
    is_program: bool,
}

fn crates_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder").to_path_buf()
}

fn read_manifest(path: &Path) -> CrateManifest {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let manifest: toml::Table = text.parse().unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let name = manifest["package"]["name"].as_str().expect("a package name").to_string();
    let dependencies = ["dependencies", "build-dependencies"]
        .iter()
        .filter_map(|section| manifest.get(*section).and_then(toml::Value::as_table))
        .flat_map(|table| table.keys().cloned())
        .collect();
    let source = path.parent().expect("the folder of the crate").join("src");
    let is_program = manifest.contains_key("bin") || source.join("main.rs").is_file() || source.join("bin").is_dir();
    let folder = path.parent().and_then(Path::parent).and_then(Path::file_name).expect("a folder");
    CrateManifest { name, layer: folder.to_string_lossy().into_owned(), dependencies, is_program }
}

fn all_manifests() -> Vec<CrateManifest> {
    let layers = LAYERS.iter().map(|layer| crates_folder().join(layer)).chain([crates_folder()]);
    let mut manifests: Vec<CrateManifest> = layers
        .flat_map(|layer| std::fs::read_dir(&layer).unwrap_or_else(|error| panic!("{}: {error}", layer.display())))
        .filter_map(|entry| {
            let manifest_path = entry.ok()?.path().join("Cargo.toml");
            manifest_path.is_file().then(|| read_manifest(&manifest_path))
        })
        .collect();
    manifests.sort_by(|first, second| first.name.cmp(&second.name));
    manifests
}

#[test]
fn every_core_crate_exists() {
    let names: Vec<String> = all_manifests().into_iter().map(|manifest| manifest.name).collect();
    for (core_crate, _) in CORE_CRATES {
        assert!(names.iter().any(|name| name == core_crate), "the core crate {core_crate} is missing");
    }
}

#[test]
fn the_folder_of_a_crate_is_its_layer() {
    let mut broken_rules = Vec::new();
    for CrateManifest { name, layer, is_program, .. } in all_manifests() {
        let is_core = CORE_CRATES.iter().any(|(core_crate, _)| *core_crate == name);
        let expected = match (is_core, is_program) {
            (true, _) => "core",
            (false, true) => "programs",
            (false, false) if name == env!("CARGO_PKG_NAME") => "crates",
            (false, false) => "adapters",
        };
        if layer != expected {
            broken_rules.push(format!("{name} is in {layer}, and is of {expected}"));
        }
    }
    assert!(broken_rules.is_empty(), "{}", broken_rules.join("\n"));
}

#[test]
fn core_crates_depend_only_on_what_they_are_allowed() {
    let mut broken_rules = Vec::new();
    for manifest in all_manifests() {
        let Some((_, allowed)) = CORE_CRATES.iter().find(|(core_crate, _)| *core_crate == manifest.name) else {
            continue;
        };
        for dependency in &manifest.dependencies {
            if !allowed.contains(&dependency.as_str()) {
                broken_rules.push(format!("{} may not depend on {dependency}", manifest.name));
            }
        }
    }
    assert!(broken_rules.is_empty(), "core crates with forbidden dependencies:\n{}", broken_rules.join("\n"));
}

#[test]
fn nothing_depends_on_a_program() {
    let manifests = all_manifests();
    let programs: Vec<&str> =
        manifests.iter().filter(|manifest| manifest.is_program).map(|manifest| manifest.name.as_str()).collect();
    for expected in ["telier", "settings-panel", "files-panel"] {
        assert!(programs.contains(&expected), "{expected} is not seen as a program");
    }
    let mut broken_rules = Vec::new();
    for manifest in &manifests {
        for dependency in &manifest.dependencies {
            if programs.contains(&dependency.as_str()) {
                broken_rules.push(format!("{} depends on the program {dependency}", manifest.name));
            }
        }
    }
    assert!(broken_rules.is_empty(), "{}", broken_rules.join("\n"));
}

/// What the code of a core crate starts with, for clippy to refuse what does
/// input or output (`clippy.toml`).
const NO_INPUT_OR_OUTPUT: &str = "#![deny(clippy::disallowed_methods, clippy::disallowed_types)]";

#[test]
fn core_crates_deny_input_and_output() {
    for (core_crate, _) in CORE_CRATES {
        let path = crates_folder().join("core").join(core_crate).join("src").join("lib.rs");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(text.lines().any(|line| line == NO_INPUT_OR_OUTPUT), "{core_crate} does not deny it");
    }
}
