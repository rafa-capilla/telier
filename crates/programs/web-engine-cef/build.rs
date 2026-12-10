//! On Windows, links CEF: the crate's own build script wants Microsoft's
//! compiler, for a C++ wrapper that nothing here uses, so it is left out (its
//! `dox` feature). Elsewhere the crate does it.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=CEF_PATH");
    println!("cargo::rerun-if-changed=../../adapters/cef-installing/pinned-windows64");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system != "windows") {
        return;
    }
    let pinned = include_str!("../../adapters/cef-installing/pinned-windows64");
    let version = pinned.lines().find_map(|line| line.strip_prefix("version=")).expect("a pinned version");
    let cef = PathBuf::from(std::env::var_os("CEF_PATH").expect("CEF_PATH, where dev/cef leaves it"));
    let library = cef.join(version).join("cef_windows_x86_64").join("libcef.lib");
    // As an argument: those go after what uses it, as this linker wants.
    println!("cargo::rustc-link-arg={}", library.display());
}
