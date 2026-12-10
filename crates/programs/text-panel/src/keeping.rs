//! What the text panel keeps with its pane (`pane.state`), so that it comes
//! back as it was and what is not written is never lost: its tabs and the
//! one in front, and of each the file, the cursor, the first line shown, the
//! view (formatted, following the end), and the text not written. A text
//! that does not fit in the state with the others goes to a file of its own
//! in telier's state folder, named after the file it is of.

use crate::Text;
use panel_protocol::MAX_STATE;
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use text_core::editing::Position;

/// Room left in the state for what is not the text.
const ROOM_FOR_THE_REST: usize = 4096;

/// The tabs, and the one in front.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptTabs {
    pub tabs: Vec<Kept>,
    #[serde(default)]
    pub front: usize,
}

/// What a tab keeps.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    path: String,
    /// The text not written, if it fits in the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unsaved: Option<String>,
    /// The file with the text not written, if it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<PathBuf>,
    #[serde(default)]
    line: usize,
    #[serde(default)]
    column: usize,
    /// The first line shown.
    #[serde(default)]
    top_line: usize,
    /// Markdown shown formatted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    formatted: bool,
    /// The view following the end of the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    following: bool,
}

/// Where the text not written of the file at `path` goes when it does not
/// fit in the state.
fn copy_of(path: &str) -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("text-unsaved").join(format!("{:016x}.txt", hash_of(path))))
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What to keep of `tabs`, with `front` in front: those with a file.
pub fn state(tabs: &mut [Text], front: usize) -> Option<String> {
    let mut room = MAX_STATE.saturating_sub(ROOM_FOR_THE_REST * tabs.len());
    let mut kept = KeptTabs::default();
    for (index, tab) in tabs.iter_mut().enumerate() {
        if let Some(tab) = tab.kept(&mut room) {
            if index <= front {
                kept.front = kept.tabs.len();
            }
            kept.tabs.push(tab);
        }
    }
    (!kept.tabs.is_empty()).then(|| serde_json::to_string(&kept).ok()).flatten()
}

/// The tabs kept in `state`, also as it was with one tab, or before that,
/// a path alone.
pub fn kept_tabs(state: &str) -> KeptTabs {
    if let Ok(kept) = serde_json::from_str::<KeptTabs>(state) {
        return kept;
    }
    let tab =
        serde_json::from_str::<Kept>(state).unwrap_or_else(|_| Kept { path: state.to_string(), ..Kept::default() });
    KeptTabs { tabs: vec![tab], front: 0 }
}

impl Text {
    /// What to keep: the file and, with changes not written, the text (here
    /// if it fits in `room`, which it takes, or else in a file of its own)
    /// and the cursor.
    fn kept(&mut self, room: &mut usize) -> Option<Kept> {
        if self.path.as_os_str().is_empty() {
            return None;
        }
        let path = std::path::absolute(&self.path).ok()?.to_string_lossy().into_owned();
        let Position { line, column } = self.editor.cursor();
        let mut kept = Kept {
            path: path.clone(),
            line,
            column,
            top_line: self.top_line,
            formatted: self.formatted,
            following: self.following,
            ..Kept::default()
        };
        let copy = copy_of(&path);
        if self.editor.modified() {
            let text = self.editor.text();
            if text.len() <= *room {
                *room -= text.len();
                kept.unsaved = Some(text);
            } else if let Some(copy) = copy.filter(|_| self.copied != Some(hash_of(&text))) {
                let hash = hash_of(&text);
                let written =
                    copy.parent().map(std::fs::create_dir_all).transpose().and_then(|_| std::fs::write(&copy, text));
                match written {
                    Ok(_) => {
                        self.copied = Some(hash);
                        kept.copy = Some(copy);
                    }
                    Err(error) => eprintln!("text: cannot keep what is not written in {}: {error}", copy.display()),
                }
            } else {
                kept.copy = copy_of(&path);
            }
        }
        if kept.copy.is_none() {
            self.forget_copy();
        }
        Some(kept)
    }

    /// Deletes the file with the text not written, if there is one.
    pub fn forget_copy(&mut self) {
        if self.copied.take().is_some() {
            let path = std::path::absolute(&self.path).unwrap_or_default();
            if let Some(copy) = copy_of(&path.to_string_lossy()) {
                let _ = std::fs::remove_file(copy);
            }
        }
    }

    /// Opens what was kept: the file and, if there was text not written,
    /// that text over it, as a change that can be undone.
    pub fn restore_kept(&mut self, kept: Kept) {
        self.open(&kept.path, None);
        let unsaved = kept.unsaved.or_else(|| std::fs::read_to_string(kept.copy.as_ref()?).ok());
        if let Some(text) = unsaved.filter(|_| self.editable()) {
            self.editor.replace_all(&text);
            if kept.copy.is_some() {
                self.copied = Some(hash_of(&text));
            }
        }
        self.editor.place(Position { line: kept.line, column: kept.column }, false);
        // Shown as it was: the view, from the same line.
        self.following = kept.following;
        self.formatted = kept.formatted;
        self.formatted_view.wanted_line = Some(kept.top_line);
        self.wanted_top_line = Some(kept.top_line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_goes_and_comes_back() {
        let kept = Kept { path: "/a.md".into(), unsaved: Some("x\n".into()), line: 1, ..Kept::default() };
        let tabs = KeptTabs { tabs: vec![kept, Kept { path: "/b.rs".into(), ..Kept::default() }], front: 1 };
        let text = serde_json::to_string(&tabs).unwrap();
        assert_eq!(kept_tabs(&text), tabs);
    }

    #[test]
    fn what_was_kept_with_one_tab_comes_back() {
        let kept = Kept { path: "/a.md".into(), line: 3, ..Kept::default() };
        let text = serde_json::to_string(&kept).unwrap();
        assert_eq!(kept_tabs(&text), KeptTabs { tabs: vec![kept], front: 0 });
        let path_alone = Kept { path: "/a.md".into(), ..Kept::default() };
        assert_eq!(kept_tabs("/a.md"), KeptTabs { tabs: vec![path_alone], front: 0 });
    }
}
