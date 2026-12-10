//! The text that is selected in a page. Only the page's own process knows it,
//! also in a field, so it is asked there; the page does not notice.

use cef::*;

const ASKED: &str = "telier.selection";
const ANSWERED: &str = "telier.selected";

/// What is selected, but not in a password.
const SCRIPT: &str = "(() => { const field = document.activeElement; \
    return field && typeof field.selectionStart === 'number' && field.type !== 'password' \
        ? field.value.slice(field.selectionStart, field.selectionEnd) : String(getSelection()); })()";

/// Asks the process of a frame.
pub fn ask(frame: &Frame) {
    frame.send_process_message(ProcessId::RENDERER, process_message_create(Some(&ASKED.into())).as_mut());
}

/// What the process of a page answers, if that is what a message is.
pub fn answered(message: &ProcessMessage) -> Option<String> {
    is_named(message, ANSWERED)
        .then(|| message.argument_list().map(|list| CefString::from(&list.string(0)).to_string()).unwrap_or_default())
}

fn is_named(message: &ProcessMessage, name: &str) -> bool {
    CefString::from(&message.name()).to_string() == name
}

fn selected(frame: &Frame) -> Option<String> {
    let (mut value, mut exception) = (None, None);
    let context = frame.v8_context()?;
    context.eval(Some(&SCRIPT.into()), None, 0, Some(&mut value), Some(&mut exception));
    // Its value is only there inside of it.
    context.enter();
    let text =
        value.filter(|value| value.is_string() != 0).map(|value| CefString::from(&value.string_value()).to_string());
    context.exit();
    text
}

wrap_render_process_handler! {

    pub struct PageProcess;

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            if let (Some(frame), Some(context)) = (frame, context) {
                crate::tools_page::prepare(frame, context);
            }
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let (Some(frame), Some(message)) = (frame, message) else { return 0 };
            if crate::tools_page::receive(frame, message) {
                return 1;
            }
            if !is_named(message, ASKED) {
                return 0;
            }
            let mut answer = process_message_create(Some(&ANSWERED.into()));
            if let Some(list) = answer.as_ref().and_then(ImplProcessMessage::argument_list) {
                list.set_string(0, Some(&selected(frame).unwrap_or_default().as_str().into()));
            }
            frame.send_process_message(ProcessId::BROWSER, answer.as_mut());
            1
        }
    }
}
