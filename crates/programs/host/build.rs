//! Gathers the descriptions of telier's panels (`panels/<kind>.toml`) and
//! their icons (`assets/panels/<kind>.svg`, if there is one) and the drawings of the controls of the
//! panes' bars (`assets/controls/<name>.svg`) into the host, so that a new panel is a new file there and no code here.

use std::fmt::Write;
use std::path::{Path, PathBuf};

fn main() {
    let crate_folder = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let panels = crate_folder.join("../../../panels").canonicalize().expect("the panels folder");
    let icons = crate_folder.join("../../../assets/panels").canonicalize().expect("the icons folder");
    println!("cargo::rerun-if-changed={}", panels.display());
    println!("cargo::rerun-if-changed={}", icons.display());
    let mut files: Vec<PathBuf> = std::fs::read_dir(&panels)
        .expect("a readable panels folder")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "toml"))
        .collect();
    files.sort();
    let mut icons_code = String::from("pub const ICONS: &[(&str, &str)] = &[\n");
    let mut code = String::from("pub const DESCRIPTIONS: &[(&str, &str)] = &[\n");
    for file in files {
        println!("cargo::rerun-if-changed={}", file.display());
        let kind = file.file_stem().expect("a file name").to_string_lossy().into_owned();
        writeln!(code, "    ({kind:?}, include_str!({:?})),", file.display().to_string()).expect("a string grows");
        let icon = icons.join(format!("{kind}.svg"));
        if icon.is_file() {
            println!("cargo::rerun-if-changed={}", icon.display());
            writeln!(icons_code, "    ({kind:?}, include_str!({:?})),", icon.display().to_string())
                .expect("a string grows");
        }
    }
    code.push_str("];\n");
    code.push_str(&icons_code);
    code.push_str("];\n");
    // The drawings of the controls of the panes' bars, by their names.
    let controls = crate_folder.join("../../../assets/controls").canonicalize().expect("the controls folder");
    println!("cargo::rerun-if-changed={}", controls.display());
    let mut drawings: Vec<PathBuf> = std::fs::read_dir(&controls)
        .expect("a readable controls folder")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "svg"))
        .collect();
    drawings.sort();
    code.push_str("pub const CONTROL_ICONS: &[(&str, &str)] = &[\n");
    for drawing in drawings {
        println!("cargo::rerun-if-changed={}", drawing.display());
        let name = drawing.file_stem().expect("a file name").to_string_lossy().into_owned();
        writeln!(code, "    ({name:?}, include_str!({:?})),", drawing.display().to_string()).expect("a string grows");
    }
    code.push_str("];\n");
    let output = std::env::var_os("OUT_DIR").expect("set by cargo");
    std::fs::write(Path::new(&output).join("panel_descriptions.rs"), code).expect("a writable output folder");
}
