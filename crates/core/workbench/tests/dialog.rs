//! The window's dialog: over whatever is shown, keeping the focus.

mod fixture;

use fixture::Fixture;
use workbench::closing::AfterClosing;
use workbench::dialog::Dialog;
use workbench::floating::FloatFrame;
use workbench::opening::{NewPane, PanePlace};

#[test]
fn a_dialog_floats_over_the_window_and_keeps_the_focus_while_open() {
    let mut fixture = Fixture::new();
    let shell = fixture.open("terminal", PanePlace::Column(usize::MAX));
    let dialog = fixture.with_ports(|workbench, ports| workbench.open_dialog(NewPane::of_kind("text"), ports)).unwrap();
    assert_eq!(fixture.workbench.focused(), Some(dialog));
    assert_eq!(fixture.workbench.focused_pane(), Some(shell));
    // It is in no workspace, and stays as another comes to the front.
    assert_eq!(fixture.workbench.locate(dialog), None);
    assert!(fixture.with_ports(|workbench, ports| workbench.new_workspace_in(0, ports)).is_ok());
    assert!(fixture.workbench.dialog().is_some());
    let terminal = fixture.workbench.front_workspace().unwrap().focus.unwrap();
    // A pane under it does not take the focus.
    assert!(!fixture.workbench.set_focus(terminal));
    assert_eq!(fixture.workbench.focused(), Some(dialog));
    let moved = FloatFrame { x: 0.0, ..Dialog::FRAME };
    assert!(fixture.workbench.place_floating(dialog, moved));
    assert_eq!(fixture.workbench.dialog().unwrap().frame, moved);
    let closed = fixture.with_ports(|workbench, ports| workbench.close_pane(dialog, ports));
    assert_eq!(closed, AfterClosing::GoOn);
    assert_eq!((fixture.workbench.dialog(), fixture.workbench.focused()), (None, Some(terminal)));
    assert!(fixture.panels.running.contains(&shell) && !fixture.panels.running.contains(&dialog));
}
