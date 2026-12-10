//! The files that a page asks for, and the menu of a point of it: the pane
//! shows both.

use crate::handlers::address_of;
use crate::page::Page;
use cef::sys::cef_context_menu_edit_state_flags_t as EditFlags;
use cef::*;
use std::sync::Arc;
use web_engine_protocol::{FromEngine, Menu, Wanted};

wrap_dialog_handler! {
    pub struct PageFiles {
        page: Arc<Page>,
    }

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            _title: Option<&CefString>,
            _default_file_path: Option<&CefString>,
            _accept_filters: Option<&mut CefStringList>,
            accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else { return 0 };
            if mode == FileDialogMode::SAVE {
                // What it saves goes by the downloads.
                callback.cancel();
                return 1;
            }
            let extensions = accept_extensions.map(std::mem::take).into_iter().flatten();
            let wanted = Wanted {
                several: mode == FileDialogMode::OPEN_MULTIPLE,
                folder: mode == FileDialogMode::OPEN_FOLDER,
                extensions: extensions.flat_map(|group| split_extensions(&group)).collect(),
            };
            if wanted.folder {
                // Of a folder, Chromium asks whether to upload it in a window
                // of its own: with no screen nobody answers it, and it falls.
                callback.cancel();
            } else {
                self.page.wait_for_files(callback.clone());
            }
            self.page.tell(&FromEngine::Files { page: self.page.id, wanted });
            1
        }
    }
}

/// CEF gives those of each filter together (`.png;.jpg`).
fn split_extensions(group: &str) -> Vec<String> {
    let names = group.split(';').map(|name| name.trim().trim_start_matches('.'));
    names.filter(|name| !name.is_empty()).map(str::to_string).collect()
}

wrap_context_menu_handler! {
    pub struct PageMenu {
        page: Arc<Page>,
    }

    impl ContextMenuHandler {
        fn run_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            _model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(params), Some(callback)) = (params, callback) else { return 0 };
            let text = |text: CefStringUserfree| CefString::from(&text).to_string();
            let (x, y) = self.page.pixels(params.xcoord(), params.ycoord());
            let flags = params.edit_state_flags();
            let has = |flag: EditFlags| flags.as_ref().0 & flag.0 != 0;
            let image = match params.has_image_contents() {
                0 => String::new(),
                _ => text(params.source_url()),
            };
            let menu = Menu {
                x,
                y,
                link: text(params.unfiltered_link_url()),
                from: address_of(frame),
                image,
                selected: text(params.selection_text()),
                editable: params.is_editable() != 0,
                can_undo: has(EditFlags::CM_EDITFLAG_CAN_UNDO),
                can_redo: has(EditFlags::CM_EDITFLAG_CAN_REDO),
            };
            // The menu is the pane's: what is chosen there comes as orders.
            callback.cancel();
            self.page.tell(&FromEngine::Menu { page: self.page.id, menu });
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split_extensions;

    #[test]
    fn extensions_of_a_filter() {
        assert_eq!(split_extensions(".png;.jpg; gif"), ["png", "jpg", "gif"]);
        assert!(split_extensions("").is_empty());
    }
}
