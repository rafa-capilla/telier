//! Projects, workspaces and templates as files, and where
//! they live. Shared by the host, which saves and opens them, and the
//! `workshop` panel, which lists them.
//!
//! A workspace is a tree of panes; each pane keeps its kind and its name,
//! and processes are not restored. A workspace template has the same shape.
//!
//! ```toml
//! name = "dev"
//!
//! [layout]
//! split = "columns"   # or "rows"
//! sizes = [60.0, 40.0] # relative weights of the children
//!
//! [[layout.children]]
//! pane = { type = "terminal", name = "shell" }
//!
//! [[layout.children]]
//! pane = { type = "diff", name = "diff" }
//! ```
//!
//! A project has a name, its root folders and its workspaces, in order; a
//! project template lists workspace templates:
//!
//! ```toml
//! name = "telier"
//! roots = ["/home/me/projects/telier"]
//! active = "dev"
//!
//! [[workspaces]]
//! name = "dev"
//! [workspaces.layout]
//! pane = { type = "terminal", name = "shell" }
//! ```
//!
//! Files: `$XDG_CONFIG_HOME/telier/projects/<name>.toml`,
//! `…/workspaces/<name>.toml` (loose workspaces),
//! `…/templates/workspaces/<name>.toml` and `…/templates/projects/<name>.toml`.
//! Projects and loose workspaces are saved as they change, so a file is always
//! what was last on screen. The recent projects are state, in
//! `$XDG_STATE_HOME/telier/recent.toml`, and so is what was open when the
//! window last changed, in `…/session.toml`: the projects by name and the
//! loose workspaces whole, since most have no file. What each pane had open
//! is in `…/panes/<identifier>`, apart from the files that can be shared.

mod loading;
mod locks;
mod moving;
mod pane_states;
mod paths;
#[cfg(test)]
mod tests;
mod toml_files;

pub use loading::*;
pub use locks::{claim, claim_state, delete, holder, Claim, Claimed};
pub use moving::{move_workspace, WorkspaceHome};
pub use pane_states::{load_state, new_state_id, remove_lost_states, remove_state, save_state};
pub use paths::{expand, session_path, FileKind};
pub use toml_files::{parse, to_toml, write_file};
