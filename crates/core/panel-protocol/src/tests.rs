use super::*;
use color_theme::Theme;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(message: T) {
    let mut out = Vec::new();
    request(&mut out, 7, &message).unwrap();
    let line = String::from_utf8(out).unwrap();
    let back = decode::<T>(line.trim_end()).unwrap();
    assert_eq!(back.id, Some(json!(7)));
    assert_eq!(back.message, message);
}

#[test]
fn messages_round_trip() {
    round_trip(ToHost::Hello {
        pane: "text-1".into(),
        accepts: vec!["text/*".into()],
        gives: vec!["text/plain".into()],
        version: VERSION,
    });
    round_trip(ToPanel::Give { request: 3, media_type: "image/png".into() });
    let png = Copied::Bytes { media_type: "image/png".into(), data: "iVBORw0K".into() };
    round_trip(ToHost::Given { request: 3, content: Some(png) });
    round_trip(ToHost::Given { request: 4, content: None });
    let strokes = json!({"strokes": [[[1.0, 2.0], [3.0, 4.5]]]});
    round_trip(ToPanel::Operate { request: 5, operation: "draw_strokes".into(), input: strokes });
    let size = json!({"width": 800, "height": 600}).as_object().cloned();
    round_trip(ToHost::Operated { request: 5, result: size, error: None });
    round_trip(ToHost::Operated { request: 6, result: None, error: Some("no strokes".into()) });
    round_trip(ToHost::Read { pane: "board".into(), types: vec!["image/png".into(), "text/plain".into()] });
    round_trip(ToHost::Read { pane: "board".into(), types: vec![] });
    round_trip(ToHost::ProjectOpenFolder { folder: "~/projects/a".into() });
    round_trip(ToHost::ChoicesGet {});
    let choice = |name: &str, kind| OpenChoice { name: name.into(), kind };
    let kinds = [ChoiceKind::Project, ChoiceKind::Workspace, ChoiceKind::Template];
    let pane = PanePreview { kind: "text".into(), left: 0.0, top: 0.25, right: 0.5, bottom: 1.0 };
    let workspaces = vec![WorkspacePreview { name: "main".into(), panes: vec![pane] }];
    let saved =
        |kind| SavedChoice { choice: choice("a", kind), folder: Some("~/a".into()), workspaces: workspaces.clone() };
    let icons = [("text".to_string(), vec![vec![(1.0, 2.5), (3.0, 4.0)]])].into();
    round_trip(ToPanel::Choices { choices: kinds.map(saved).into(), icons });
    kinds.into_iter().for_each(|kind| round_trip(ToHost::ChoiceDelete { choice: choice("a", kind) }));
    for project in [None, Some("a".to_string())] {
        let workspace = SavedWorkspace { project: project.clone(), name: "main".into() };
        round_trip(ToHost::ChoiceMove { workspace, to: project });
    }
    round_trip(ToPanel::ChoiceMoved { error: None });
    round_trip(ToPanel::ChoiceMoved { error: Some("it is open".into()) });
    round_trip(ToPanel::ChoiceDeleted { error: None });
    round_trip(ToPanel::ChoiceDeleted { error: Some("it is open".into()) });
    round_trip(ToPanel::FolderTaken { error: None });
    round_trip(ToPanel::FolderTaken { error: Some("/x is not a folder".into()) });
    round_trip(ToHost::Open {
        kind: "text".into(),
        arguments: vec!["/a".into()],
        at: Some(OpenAt::Spot(Spot::Left)),
        name: Some("results".into()),
        working_folder: Some("/home/u/project".into()),
    });
    round_trip(ToHost::Open {
        kind: "text".into(),
        arguments: vec![],
        at: Some(OpenAt::Index(2)),
        name: None,
        working_folder: None,
    });
    round_trip(ToHost::Open {
        kind: "diff".into(),
        arguments: vec![],
        at: Some(OpenAt::Spot(Spot::Modal)),
        name: None,
        working_folder: None,
    });
    round_trip(ToHost::Open {
        kind: "terminal".into(),
        arguments: vec![],
        at: Some(OpenAt::Spot(Spot::AttachedWindow)),
        name: None,
        working_folder: None,
    });
    round_trip(ToHost::List {});
    round_trip(ToHost::Kinds {});
    round_trip(ToHost::Title { title: "vim notes.md".into() });
    round_trip(ToHost::Showing { path: Some("/a/notes.md".into()), media_type: Some("text/markdown".into()) });
    round_trip(ToHost::Showing { path: None, media_type: None });
    round_trip(ToHost::State { state: Some("{\"tabs\":[]}\n".into()) });
    round_trip(ToHost::State { state: None });
    round_trip(ToHost::Controls { on: vec!["formatted".into()] });
    round_trip(ToHost::Controls { on: vec![] });
    round_trip(ToHost::Losing { losses: vec![Loss::Unsaved] });
    round_trip(ToHost::Losing { losses: vec![Loss::Running { program: "cargo".into(), comes_back: false }] });
    round_trip(ToHost::Losing { losses: vec![] });
    round_trip(ToHost::AskClosing { what: "shell".into(), losses: vec![Loss::Unsaved], tag: "tab".into() });
    round_trip(ToPanel::Answered { tag: "tab".into() });
    round_trip(ToPanel::Control { name: "formatted".into() });
    round_trip(ToPanel::Restore { state: Some("a \"text\"".into()) });
    round_trip(ToPanel::Restore { state: None });
    round_trip(ToHost::SettingsWatch {});
    round_trip(ToHost::DragStart { drag: 1, media_type: "text/rust".into() });
    round_trip(ToHost::ContentOpen { path: "/p/a.rs".into(), media_type: "text/rust".into(), new_tab: true });
    round_trip(ToHost::ContentOpen { path: "/p/a.rs".into(), media_type: "text/rust".into(), new_tab: false });
    round_trip(ToPanel::DragEnd { drag: 1, target: Some(":1:notes".into()) });
    round_trip(ToPanel::DragEnd { drag: 2, target: None });
    round_trip(ToHost::Caller { pane: "7".into() });
    round_trip(ToHost::SettingsSet(SettingsChange { tabs: Some(Edge::Left), ..SettingsChange::default() }));
    use color_theme::{AccentPart, Base, BasePart, Look, LookChange, OpacityPart, Tint};
    let mut look = Look::default();
    for change in [
        LookChange::Base(Base::Dune),
        LookChange::Accent(Tint::Mint),
        LookChange::Reset,
        LookChange::BasePart(BasePart::Bars, Base::Mint),
        LookChange::AccentPart(AccentPart::Active, Tint::Pink),
        LookChange::Opacity(OpacityPart::PaneBackground, 50),
        LookChange::Opacity(OpacityPart::ActiveTab, 75),
    ] {
        look = look.with(Theme::Dark, change);
        round_trip(ToHost::SettingsSet(SettingsChange { look: Some(change), ..SettingsChange::default() }));
    }
    round_trip(ToPanel::Settings(WindowSettings {
        theme: Theme::Light,
        look,
        tabs: Edge::Top,
        new_panes: Edge::Right,
        rounded: false,
        follows_system: true,
        shortcuts: vec![Shortcut {
            context: "navigation".into(),
            context_label: "While navigating".into(),
            action: "pane.close".into(),
            label: "Close the pane".into(),
            keys: vec![KeyChord { code: "Delete".into(), ctrl: false, alt: false, shift: false }],
            changed: true,
        }],
    }));
    let chords = vec![KeyChord { code: "KeyW".into(), ctrl: true, alt: true, shift: false }];
    for change in [
        ShortcutChange::Set { context: "window".into(), action: "navigation.start".into(), keys: chords },
        ShortcutChange::Reset { context: "window".into(), action: "navigation.start".into() },
        ShortcutChange::ResetAll,
    ] {
        round_trip(ToHost::SettingsSet(SettingsChange { shortcut: Some(change), ..SettingsChange::default() }));
    }
    round_trip(ToHost::KeysGrab { grab: true });
    round_trip(ToHost::SettingsSet(SettingsChange { rounded: Some(false), ..SettingsChange::default() }));
    round_trip(ToHost::SettingsSet(SettingsChange { follows_system: Some(true), ..SettingsChange::default() }));
    round_trip(ToHost::Open {
        kind: "terminal".into(),
        arguments: vec!["-e".into(), "vim".into(), "/a/notes.md".into()],
        at: Some(OpenAt::Over { over: "text-1".into() }),
        name: None,
        working_folder: Some("/a".into()),
    });
    round_trip(ToPanel::Compose { text: "に".into(), caret: 1 });
    round_trip(ToPanel::Commit { text: "日本語".into() });
    round_trip(ToHost::TextInput { area: Some(TextArea { x: -1, y: 2, width: 3, height: 4 }) });
    round_trip(ToHost::TextInput { area: None });
    round_trip(ToPanel::FrameDone {});
    round_trip(ToPanel::Key(KeyInput { key: Some("Enter".into()), ctrl: true, ..Default::default() }));
    round_trip(ToPanel::Key(KeyInput {
        text: Some("A".into()),
        shift: true,
        meta: true,
        code: Some("KeyA".into()),
        base: Some("a".into()),
        repeat: true,
        ..Default::default()
    }));
    round_trip(ToPanel::Deliver { path: "/tmp/x.md".into(), media_type: None, new_tab: false });
    round_trip(ToPanel::Deliver { path: "/tmp/x.md".into(), media_type: None, new_tab: true });
    round_trip(ToPanel::Deliver { path: "/tmp/x.diff".into(), media_type: Some("text/x-diff".into()), new_tab: false });
    round_trip(ToPanel::Scroll(ScrollInput { lines: -3, down: 4.5, ctrl: true, ..ScrollInput::default() }));
    round_trip(ToPanel::Mouse(MouseInput { x: 12.5, y: 40.0, action: MouseAction::Press, ..Default::default() }));
    round_trip(ToPanel::Mouse(MouseInput {
        x: -3.0,
        y: 9.0,
        action: MouseAction::Move,
        button: Some(MouseButton::Right),
        shift: true,
        ctrl: true,
        alt: true,
    }));
    round_trip(ToPanel::Clipboard { content: Copied::Text { text: "hi".into() }, which: Clipboard::Primary });
    let image = Copied::Bytes { media_type: "image/png".into(), data: "iVBORw0KGgo=".into() };
    round_trip(ToPanel::Clipboard { content: image, which: Clipboard::Clipboard });
    round_trip(ToHost::ClipboardSet { content: Copied::Text { text: "hi".into() }, which: Clipboard::Clipboard });
    let image = Copied::Bytes { media_type: "image/png".into(), data: "iVBORw0KGgo=".into() };
    round_trip(ToHost::ClipboardSet { content: image, which: Clipboard::Clipboard });
    // Text as panels sent it before there were bytes.
    let text: ToHost = serde_json::from_str(r#"{"method":"clipboard.set","params":{"text":"hi"}}"#).unwrap();
    assert_eq!(text, ToHost::ClipboardSet { content: Copied::Text { text: "hi".into() }, which: Clipboard::Clipboard });
    round_trip(ToHost::ClipboardGet { which: Clipboard::Primary, types: vec![] });
    round_trip(ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec!["image/png".into()] });
    round_trip(ToHost::Pointer { shape: "text".into() });
    round_trip(ToPanel::Configure {
        width: 800,
        height: 600,
        scale: 1.5,
        buffer: "/run/b".into(),
        theme: Theme::Light,
        palette: Some(color_theme::LIGHT),
    });
    round_trip(ToHost::Open {
        kind: "diff".into(),
        arguments: vec![],
        at: Some(OpenAt::Beside { pane: "shell".into(), edge: Edge::Bottom }),
        name: None,
        working_folder: None,
    });
    round_trip(ToHost::Move { pane: "a".into(), target: "b".into(), edge: Some(Edge::Top) });
    round_trip(ToHost::Move { pane: "a".into(), target: "b".into(), edge: None });
    round_trip(ToHost::WorkspaceSave { name: Some("dev".into()), pane: Some("terminal-1".into()) });
    round_trip(ToHost::WorkspaceSave { name: None, pane: None });
    round_trip(ToHost::WorkspaceOpen { name: "dev".into() });
    round_trip(ToHost::WorkspaceList {});
    round_trip(ToHost::WorkspaceNew {});
    round_trip(ToHost::ProjectOpen { name: "telier".into(), workspace: Some("review".into()) });
}

#[test]
fn wire_format() {
    let mut out = Vec::new();
    send(&mut out, &ToPanel::Focus { focused: true }).unwrap();
    let message: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(message, json!({"jsonrpc": "2.0", "method": "pane.focus", "params": {"focused": true}}));
    assert_eq!(out.last(), Some(&b'\n'));
}

#[test]
fn lenient_decoding() {
    // No params, null id: a notification with no fields.
    let decoded = decode::<ToHost>(r#"{"jsonrpc":"2.0","method":"pane.list","id":null}"#).unwrap();
    assert_eq!((decoded.id, decoded.message), (None, ToHost::List {}));
    // Defaults and unknown fields.
    let decoded = decode::<ToHost>(r#"{"method":"pane.open","params":{"kind":"pins","extra":1}}"#).unwrap();
    assert_eq!(
        decoded.message,
        ToHost::Open { kind: "pins".into(), arguments: vec![], at: None, name: None, working_folder: None }
    );
    let decoded = decode::<ToHost>(r#"{"method":"pane.hello","params":{"pane":"pins-1"}}"#).unwrap();
    assert_eq!(decoded.message, ToHost::Hello { pane: "pins-1".into(), accepts: vec![], gives: vec![], version: 1 });
    assert!(decode::<ToHost>(r#"{"method":"pane.nope"}"#).is_err());
    // A host that says no theme means the dark one.
    let decoded =
        decode::<ToPanel>(r#"{"method":"pane.configure","params":{"width":1,"height":1,"scale":1.0,"buffer":"b"}}"#)
            .unwrap();
    assert!(matches!(decoded.message, ToPanel::Configure { theme: Theme::Dark, .. }));
    assert!(decode::<ToHost>("not json").is_err());
}

#[test]
fn pane_list_round_trip() {
    let list = PaneList {
        panes: vec![PaneInfo {
            pane: "results".into(),
            address: "telier:dev:results".into(),
            kind: "text".into(),
            title: "notes.md".into(),
            accepts: vec!["text/*".into()],
            gives: vec!["text/plain".into()],
            width: 0.5,
            height: 1.0,
            workspace: "dev".into(),
        }],
        focus: Some("telier:dev:results".into()),
    };
    let back: PaneList = serde_json::from_value(serde_json::to_value(&list).unwrap()).unwrap();
    assert_eq!(back, list);
}

#[test]
fn workspace_list_round_trip() {
    let list = WorkspaceList {
        project: Some("telier".into()),
        workspaces: vec![WorkspaceInfo { name: "dev".into(), active: true, panes: vec!["shell".into()] }],
    };
    let back: WorkspaceList = serde_json::from_value(serde_json::to_value(&list).unwrap()).unwrap();
    assert_eq!(back, list);
    assert_eq!("bottom".parse::<Edge>(), Ok(Edge::Bottom));
    assert!("up".parse::<Edge>().is_err());
}

#[test]
fn replies() {
    let mut out = Vec::new();
    reply(&mut out, &json!(1), Ok(json!({"pane": "text-2"}))).unwrap();
    let opened: Opened = decode_reply(std::str::from_utf8(&out).unwrap()).unwrap();
    assert_eq!(opened.pane, "text-2");
    out.clear();
    reply(&mut out, &json!(1), Err("no pane 'x'".into())).unwrap();
    assert_eq!(decode_reply::<Opened>(std::str::from_utf8(&out).unwrap()), Err("no pane 'x'".into()));
}

#[test]
fn a_wheel_of_lines_only() {
    let message = decode::<ToPanel>(r#"{"jsonrpc":"2.0","method":"input.scroll","params":{"lines":-3}}"#).unwrap();
    assert_eq!(message.message, ToPanel::Scroll(ScrollInput { lines: -3, ..ScrollInput::default() }));
}

#[test]
fn only_a_program_that_does_not_come_back_is_lost_when_kept() {
    assert!(!Loss::Unsaved.lost_when_kept());
    assert!(!Loss::Running { program: "htop".into(), comes_back: true }.lost_when_kept());
    assert!(Loss::Running { program: "cargo".into(), comes_back: false }.lost_when_kept());
}
