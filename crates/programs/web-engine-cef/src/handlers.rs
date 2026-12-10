//! What CEF tells of a page.

use crate::asking::{PageDownloads, PageQuestions};
use crate::asking_files::{PageFiles, PageMenu};
use crate::page::Page;
use crate::picture::Layer;
use crate::pointer;
use cef::*;
use std::sync::Arc;
use web_engine_protocol::{Area, FromEngine};

/// What an address that was stopped, or that is a download, fails with.
const ABORTED: i32 = -3;

/// Where a frame is; nowhere, if it is not known.
pub fn address_of(frame: Option<&mut Frame>) -> String {
    frame.map(|frame| CefString::from(&frame.url()).to_string()).unwrap_or_default()
}

wrap_client! {
    pub struct PageClient {
        page: Arc<Page>,
    }

    impl Client {
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let Some(message) = message else { return 0 };
            if let Some(text) = crate::tools_page::said(message) {
                self.page.say_as_tools(&text);
                return 1;
            }
            let Some(text) = crate::selection::answered(message) else { return 0 };
            self.page.tell(&FromEngine::Copied { page: self.page.id, text });
            1
        }

        fn render_handler(&self) -> Option<RenderHandler> {
            Some(PageRender::new(self.page.clone()))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PageLife::new(self.page.clone()))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(PageDisplay::new(self.page.clone()))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(PageLoad::new(self.page.clone()))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(PageRequests::new(self.page.clone()))
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(PageQuestions::new(self.page.clone()))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(PageDownloads::new(self.page.clone()))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(PageMenu::new(self.page.clone()))
        }

        fn dialog_handler(&self) -> Option<DialogHandler> {
            Some(PageFiles::new(self.page.clone()))
        }
    }
}

wrap_render_handler! {
    struct PageRender {
        page: Arc<Page>,
    }

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(rect) = rect {
                let (width, height, _) = self.page.view();
                *rect = Rect { x: 0, y: 0, width, height };
            }
        }

        fn screen_info(
            &self,
            _browser: Option<&mut Browser>,
            screen_info: Option<&mut ScreenInfo>,
        ) -> ::std::os::raw::c_int {
            let Some(screen_info) = screen_info else { return 0 };
            let (width, height, scale) = self.page.view();
            screen_info.device_scale_factor = scale as f32;
            (screen_info.depth, screen_info.depth_per_component) = (24, 8);
            screen_info.rect = Rect { x: 0, y: 0, width, height };
            screen_info.available_rect = screen_info.rect.clone();
            1
        }

        fn on_popup_show(&self, _browser: Option<&mut Browser>, show: ::std::os::raw::c_int) {
            self.page.paint(|picture, _| {
                picture.list_shown = show != 0;
                picture.list = Layer::default();
            });
        }

        fn on_popup_size(&self, _browser: Option<&mut Browser>, rect: Option<&Rect>) {
            if let Some(rect) = rect {
                self.page.paint(|picture, scale| {
                    let pixels = |units: i32| (f64::from(units) * scale).round() as i32;
                    picture.corner = (pixels(rect.x), pixels(rect.y));
                });
            }
        }

        fn on_virtual_keyboard_requested(&self, _browser: Option<&mut Browser>, input_mode: TextInputMode) {
            let editing = input_mode != TextInputMode::NONE;
            self.page.tell(&FromEngine::Editing { page: self.page.id, editing });
        }

        fn on_ime_composition_range_changed(
            &self,
            _browser: Option<&mut Browser>,
            _selected_range: Option<&Range>,
            character_bounds: Option<&[Rect]>,
        ) {
            // Where the list of the input method goes: under the last one.
            let Some(last) = character_bounds.and_then(<[Rect]>::last) else { return };
            let (x, y) = self.page.pixels(last.x, last.y);
            let (width, height) = self.page.pixels(last.width, last.height);
            let length = |pixels: i32| u32::try_from(pixels).unwrap_or_default();
            let area = Area { x, y, width: length(width), height: length(height) };
            self.page.tell(&FromEngine::Composing { page: self.page.id, area });
        }

        fn on_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            buffer: *const u8,
            width: ::std::os::raw::c_int,
            height: ::std::os::raw::c_int,
        ) {
            let (Ok(width), Ok(height)) = (usize::try_from(width), usize::try_from(height)) else { return };
            if buffer.is_null() {
                return;
            }
            // SAFETY: CEF gives `width` by `height` pixels of four bytes,
            // which are its own until this returns.
            let bytes = unsafe { std::slice::from_raw_parts(buffer, width * height * 4) };
            self.page.paint(|picture, _| {
                let layer = if type_ == PaintElementType::POPUP { &mut picture.list } else { &mut picture.page };
                (layer.width, layer.height) = (width, height);
                layer.bytes.clear();
                layer.bytes.extend_from_slice(bytes);
            });
        }
    }
}

wrap_life_span_handler! {
    struct PageLife {
        page: Arc<Page>,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB {
                let url = target_url.map(CefString::to_string).unwrap_or_default();
                self.page.tell(&FromEngine::Behind { page: self.page.id, url, from: address_of(frame) });
                return 1;
            }
            let (Some(window_info), Some(client), Some(settings)) = (window_info, client, settings) else { return 1 };
            let opener = &self.page;
            let (size, scale) = opener.size();
            let page = match opener.panes.page(opener.pane, None, size, scale, opener.teller()) {
                Ok(page) => page,
                Err(error) => {
                    eprintln!("telier-web-cef: a window that a page opens: {error}");
                    return 1;
                }
            };
            opener.opening(popup_id, page.id);
            *window_info = WindowInfo::default().set_as_windowless(Default::default());
            *settings = crate::panes::settings();
            opener.tell(&FromEngine::Opened { page: page.id, opener: opener.id });
            *client = Some(PageClient::new(page));
            0
        }

        fn on_before_popup_aborted(&self, _browser: Option<&mut Browser>, popup_id: ::std::os::raw::c_int) {
            if let Some(page) = self.page.not_opened(popup_id) {
                self.page.panes.forget(self.page.pane, page);
                self.page.tell(&FromEngine::Closed { page });
            }
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                self.page.take(browser.clone());
            }
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            self.page.lose();
        }
    }
}

wrap_display_handler! {
    struct PageDisplay {
        page: Arc<Page>,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if let (Some(_), Some(url)) = (frame.filter(|frame| frame.is_main() != 0), url) {
                self.page.tell(&FromEngine::Address { page: self.page.id, url: url.to_string() });
                self.page.tell_history();
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(title) = title {
                self.page.tell(&FromEngine::Title { page: self.page.id, title: title.to_string() });
            }
        }

        fn on_tooltip(
            &self,
            _browser: Option<&mut Browser>,
            text: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let text = text.map(|text| text.to_string()).unwrap_or_default();
            self.page.tell(&FromEngine::Tooltip { page: self.page.id, text });
            1
        }

        fn on_cursor_change(
            &self,
            _browser: Option<&mut Browser>,
            _cursor: sys::cef_cursor_handle_t,
            type_: CursorType,
            _custom_cursor_info: Option<&CursorInfo>,
        ) -> ::std::os::raw::c_int {
            let shape = pointer::name(type_).to_string();
            self.page.tell(&FromEngine::Pointer { page: self.page.id, shape });
            1
        }
    }
}

wrap_load_handler! {
    struct PageLoad {
        page: Arc<Page>,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            _can_go_back: ::std::os::raw::c_int,
            _can_go_forward: ::std::os::raw::c_int,
        ) {
            self.page.tell(&FromEngine::Loading { page: self.page.id, loading: is_loading != 0 });
            self.page.tell_history();
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let is_main = frame.is_some_and(|frame| frame.is_main() != 0);
            if !is_main || error_code.get_raw() == ABORTED {
                return;
            }
            let text = |text: Option<&CefString>| text.map(CefString::to_string).unwrap_or_default();
            let (url, why) = (text(failed_url), text(error_text));
            self.page.tell(&FromEngine::Failed { page: self.page.id, url, why });
        }
    }
}

wrap_request_handler! {
    struct PageRequests {
        page: Arc<Page>,
    }

    impl RequestHandler {
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if target_disposition == WindowOpenDisposition::CURRENT_TAB {
                return 0;
            }
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            self.page.tell(&FromEngine::Behind { page: self.page.id, url, from: address_of(frame) });
            1
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            self.page.tell(&FromEngine::Crashed { page: self.page.id });
        }
    }
}
