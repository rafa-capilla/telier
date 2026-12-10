//! The program of the engine, where it is one by itself. On Windows it is the
//! library, which the program that CEF brings loads (`windows_entry`).

fn main() -> anyhow::Result<()> {
    let code = web_engine_cef::run(std::ptr::null_mut())?;
    std::process::exit(code)
}
