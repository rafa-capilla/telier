// Builds the C bridge and links libghostty-vt (static), already built by
// dev/libghostty-vt. GHOSTTY_DIR points to the folder with its zig-out.
fn main() {
    let folder = std::env::var("GHOSTTY_DIR").unwrap_or_else(|_| "/ghostty".into());
    println!("cargo:rerun-if-changed=vt/shim.c");
    println!("cargo:rerun-if-env-changed=GHOSTTY_DIR");
    println!("cargo:rerun-if-changed={folder}/zig-out/lib");
    cc::Build::new()
        .file("vt/shim.c")
        .include(format!("{folder}/zig-out/include"))
        .define("GHOSTTY_STATIC", None)
        .compile("mzshim");
    println!("cargo:rustc-link-search=native={folder}/zig-out/lib");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "windows");
    println!("cargo:rustc-link-lib=static={}", if windows { "ghostty-vt-static" } else { "ghostty-vt" });
}
