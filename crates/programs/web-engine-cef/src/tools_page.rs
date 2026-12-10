//! The page of the developer tools, in its own process: the WebSocket that
//! they find there, and what goes and comes through it.

use crate::page::Page;
use cef::*;

/// Where the tools are, and that they speak through what is put here.
pub const URL: &str = "devtools://devtools/bundled/devtools_app.html?ws=telier.invalid/page";

const SAID: &str = "telier.tools.said";
const GIVEN: &str = "telier.tools.given";
const SEND: &str = "telierSend";
const RECEIVE: &str = "telierReceive";

/// In place of the WebSocket. What comes before they listen is not lost.
const SCRIPT: &str = "(() => { const send = globalThis.telierSend; let socket = null; \
    globalThis.WebSocket = class { \
        constructor() { socket = this; this.readyState = 0; \
            setTimeout(() => { this.readyState = 1; this.onopen && this.onopen({}); }, 0); } \
        send(text) { send(text); } \
        close() { this.readyState = 3; this.onclose && this.onclose({}); } }; \
    globalThis.telierReceive = text => { socket && socket.onmessage && socket.onmessage({ data: text }); }; })()";

/// Gives a message to the tools.
pub fn give(tools: &Page, message: &str) {
    let Some(frame) = tools.main_frame() else { return };
    let mut sent = process_message_create(Some(&GIVEN.into()));
    if let Some(list) = sent.as_ref().and_then(ImplProcessMessage::argument_list) {
        list.set_string(0, Some(&message.into()));
    }
    frame.send_process_message(ProcessId::RENDERER, sent.as_mut());
}

/// What the tools say, if that is what a message is.
pub fn said(message: &ProcessMessage) -> Option<String> {
    named(message, SAID)
}

fn named(message: &ProcessMessage, name: &str) -> Option<String> {
    (CefString::from(&message.name()).to_string() == name)
        .then(|| message.argument_list().map(|list| CefString::from(&list.string(0)).to_string()).unwrap_or_default())
}

/// In the process of a page: puts the WebSocket there, if they are the tools.
pub fn prepare(frame: &Frame, context: &V8Context) {
    if frame.is_main() == 0 || !CefString::from(&frame.url()).to_string().starts_with(URL) {
        return;
    }
    let Some(global) = context.global() else { return };
    let mut send = cef::v8_value_create_function(Some(&SEND.into()), Some(&mut Send::new(frame.clone())));
    global.set_value_bykey(Some(&SEND.into()), send.as_mut(), V8Propertyattribute::default());
    let (mut value, mut exception) = (None, None);
    context.eval(Some(&SCRIPT.into()), None, 0, Some(&mut value), Some(&mut exception));
}

/// In the process of a page: gives it a message, if that is what it is.
/// Returns whether it is.
pub fn receive(frame: &Frame, message: &ProcessMessage) -> bool {
    let Some(text) = named(message, GIVEN) else { return false };
    let Some(context) = frame.v8_context() else { return true };
    context.enter();
    let function = context.global().and_then(|global| global.value_bykey(Some(&RECEIVE.into())));
    if let Some(function) = function.filter(|function| function.is_function() != 0) {
        function.execute_function(None, Some(&[cef::v8_value_create_string(Some(&text.as_str().into()))]));
    }
    context.exit();
    true
}

wrap_v8_handler! {
    struct Send {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(Some(text)) = arguments.and_then(<[_]>::first) else { return 0 };
            let mut sent = process_message_create(Some(&SAID.into()));
            if let Some(list) = sent.as_ref().and_then(ImplProcessMessage::argument_list) {
                let text = CefString::from(&text.string_value());
                list.set_string(0, Some(&text));
            }
            self.frame.send_process_message(ProcessId::BROWSER, sent.as_mut());
            1
        }
    }
}
