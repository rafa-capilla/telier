//! Web panel: pages of the web, HTML and PDF, which the engine has
//! (`web-engine-protocol`). Its first argument is an address or a file.
//! Ctrl+L goes to the address; F5 or Ctrl+R reloads; Alt+Left and Alt+Right go
//! back and forward.

mod client;
mod engine;
mod input;
mod launching;
mod page;
mod panel;
mod saving;

fn main() -> anyhow::Result<()> {
    panel_toolkit::run(&mut panel::Web::new(std::env::args().nth(1)))
}
