//! The questions and the downloads of a page, as CEF tells of them.

use crate::page::Page;
use cef::*;
use std::sync::Arc;
use web_engine_protocol::FromEngine;

wrap_jsdialog_handler! {
    pub struct PageQuestions {
        page: Arc<Page>,
    }

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            _origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            _suppress_message: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            ask(&self.page, message_text, default_prompt_text, dialog_type, callback)
        }

        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            _is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            ask(&self.page, Some(&"Leave this page? What you changed may not be saved.".into()), None, JsdialogType::CONFIRM, callback)
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            self.page.stop_asking();
        }
    }
}

fn ask(
    page: &Arc<Page>,
    message: Option<&CefString>,
    proposed: Option<&CefString>,
    kind: JsdialogType,
    callback: Option<&mut JsdialogCallback>,
) -> i32 {
    let Some(callback) = callback else { return 0 };
    page.ask(callback.clone());
    let text = |text: Option<&CefString>| text.map(CefString::to_string).unwrap_or_default();
    let (message, proposed) = (text(message), text(proposed));
    let (is_question, is_prompt) = (kind != JsdialogType::ALERT, kind == JsdialogType::PROMPT);
    page.tell(&FromEngine::Dialog { page: page.id, message, is_question, is_prompt, proposed });
    1
}

wrap_download_handler! {
    pub struct PageDownloads {
        page: Arc<Page>,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(item), Some(callback)) = (download_item, callback) else { return 0 };
            let id = download_id(item.id());
            let path = self.page.panes.downloads_folder().join(&id);
            let name = suggested_name.map(CefString::to_string).unwrap_or_default();
            self.page.tell(&FromEngine::DownloadBegan { page: self.page.id, id, name });
            callback.cont(Some(&path.to_string_lossy().as_ref().into()), 0);
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let (Some(item), Some(callback)) = (download_item, callback) else { return };
            let (number, page) = (item.id(), self.page.id);
            let id = download_id(number);
            if item.is_complete() != 0 {
                self.page.panes.downloaded(number);
                let path = CefString::from(&item.full_path()).to_string();
                self.page.tell(&FromEngine::DownloadEnded { page, id, path });
            } else if item.is_canceled() != 0 || item.is_interrupted() != 0 {
                self.page.panes.downloaded(number);
                self.page.tell(&FromEngine::DownloadStopped { page, id });
            } else {
                let bytes = |bytes: i64| u64::try_from(bytes).unwrap_or_default();
                let (received, total) = (bytes(item.received_bytes()), bytes(item.total_bytes()));
                self.page.tell(&FromEngine::DownloadWentOn { page, id, received, total });
                self.page.panes.downloading(self.page.pane, number, callback);
            }
        }
    }
}

/// A name that no other engine gives.
fn download_id(number: u32) -> String {
    format!("{}-{number}", std::process::id())
}
