use super::*;

fn at(line: usize, column: usize) -> Position {
    Position { line, column }
}

fn editor_at(text: &str, position: Position) -> Editor {
    let mut editor = Editor::new(text);
    editor.place(position, false);
    editor
}

#[test]
fn the_text_keeps_its_line_endings_and_final_one() {
    assert_eq!(Editor::new("a\r\nb\r\n").text(), "a\r\nb\r\n");
    assert_eq!(Editor::new("a\nb").text(), "a\nb");
    assert_eq!(Editor::new("").lines(), [""]);
    assert_eq!(Editor::new("a\n\n").lines(), ["a", ""]);
}

#[test]
fn typing_writes_at_the_cursor_and_over_the_selection() {
    let mut editor = editor_at("hello world", at(0, 5));
    editor.type_text(",");
    assert_eq!(editor.lines(), ["hello, world"]);
    assert_eq!(editor.cursor(), at(0, 6));
    editor.move_cursor(Motion::WordRight, true);
    editor.type_text(" there");
    assert_eq!(editor.lines(), ["hello, there"]);
    assert_eq!(editor.cursor(), at(0, 12));
}

#[test]
fn several_lines_go_in_with_the_rest_after_them() {
    let mut editor = editor_at("ab", at(0, 1));
    editor.type_text("1\n2\n3");
    assert_eq!(editor.lines(), ["a1", "2", "3b"]);
    assert_eq!(editor.cursor(), at(2, 1));
    assert_eq!(editor.text_between(at(0, 1), at(2, 1)), "1\n2\n3");
}

#[test]
fn a_new_line_is_indented_as_its_own() {
    let mut editor = editor_at("    let x = 1;", at(0, 14));
    editor.new_line();
    assert_eq!(editor.lines(), ["    let x = 1;", "    "]);
    assert_eq!(editor.cursor(), at(1, 4));
}

#[test]
fn erasing_goes_across_lines_and_takes_the_selection() {
    let mut editor = editor_at("ab\ncd", at(1, 0));
    editor.erase(Motion::Left);
    assert_eq!(editor.lines(), ["abcd"]);
    editor.erase(Motion::Right);
    assert_eq!(editor.lines(), ["abd"]);
    editor.select_all();
    editor.erase(Motion::Left);
    assert_eq!(editor.lines(), [""]);
}

#[test]
fn words_are_runs_of_the_same_kind_of_character() {
    let mut editor = editor_at("let value = other.field;", at(0, 0));
    editor.move_cursor(Motion::WordRight, false);
    assert_eq!(editor.cursor(), at(0, 3));
    editor.move_cursor(Motion::WordRight, false);
    assert_eq!(editor.cursor(), at(0, 9));
    editor.place(at(0, 18), false);
    editor.move_cursor(Motion::WordLeft, false);
    assert_eq!(editor.cursor(), at(0, 17));
    editor.move_cursor(Motion::WordLeft, false);
    assert_eq!(editor.cursor(), at(0, 12));
    editor.select_word(at(0, 14));
    assert_eq!(editor.selected_text().as_deref(), Some("other"));
}

#[test]
fn the_line_start_is_its_indent_and_then_its_start() {
    let mut editor = editor_at("    code", at(0, 6));
    editor.move_cursor(Motion::LineStart, false);
    assert_eq!(editor.cursor(), at(0, 4));
    editor.move_cursor(Motion::LineStart, false);
    assert_eq!(editor.cursor(), at(0, 0));
}

#[test]
fn up_and_down_keep_to_the_column() {
    let mut editor = editor_at("long line\nab\nlong line", at(0, 7));
    editor.move_cursor(Motion::Lines(1), false);
    assert_eq!(editor.cursor(), at(1, 2));
    editor.move_cursor(Motion::Lines(1), false);
    assert_eq!(editor.cursor(), at(2, 7));
    editor.move_cursor(Motion::Lines(-10), false);
    assert_eq!(editor.cursor(), at(0, 7));
}

#[test]
fn left_of_a_selection_goes_to_its_start() {
    let mut editor = editor_at("abcd", at(0, 1));
    editor.move_cursor(Motion::Right, true);
    editor.move_cursor(Motion::Right, true);
    assert_eq!(editor.selected_text().as_deref(), Some("bc"));
    editor.move_cursor(Motion::Left, false);
    assert_eq!((editor.cursor(), editor.selection()), (at(0, 1), None));
}

#[test]
fn a_run_of_typing_is_undone_at_once_and_redone() {
    let mut editor = editor_at("", at(0, 0));
    editor.type_text("a");
    editor.type_text("b");
    editor.new_line();
    editor.type_text("c");
    editor.undo();
    assert_eq!(editor.lines(), ["ab", ""]);
    editor.undo();
    assert_eq!(editor.lines(), ["ab"]);
    editor.undo();
    assert_eq!(editor.lines(), [""]);
    editor.redo();
    assert_eq!(editor.lines(), ["ab"]);
    assert_eq!(editor.cursor(), at(0, 2));
}

#[test]
fn all_is_replaced_as_the_text_of_a_file_and_undone() {
    let mut editor = editor_at("mine\n", at(0, 2));
    editor.replace_all("mine and more\n");
    assert_eq!((editor.text().as_str(), editor.modified()), ("mine and more\n", true));
    editor.undo();
    assert_eq!((editor.text().as_str(), editor.modified()), ("mine\n", false));
}

#[test]
fn a_change_on_disk_is_shown_with_the_cursor_on_its_line() {
    let mut editor = editor_at("a\nb\nc", at(2, 1));
    let old = editor.read_again("new\na\nb\nc\n");
    assert_eq!(old.as_deref(), Some(&["a".to_string(), "b".into(), "c".into()][..]));
    assert_eq!(editor.cursor(), at(3, 1));
    assert!(!editor.modified());
    assert_eq!(editor.text(), "new\na\nb\nc\n");
}

#[test]
fn a_change_on_disk_waits_while_there_are_changes_here() {
    let mut editor = editor_at("a", at(0, 1));
    editor.type_text("!");
    assert_eq!(editor.read_again("b"), None);
    assert!(editor.disk_changed());
    assert_eq!(editor.lines(), ["a!"]);
    editor.keep_mine();
    assert!(!editor.disk_changed());
    assert!(editor.modified());
    assert!(editor.may_write_over("b"));
}

#[test]
fn taking_the_disk_drops_the_changes_here() {
    let mut editor = editor_at("a", at(0, 1));
    editor.type_text("!");
    editor.read_again("b");
    editor.take_disk();
    assert_eq!(editor.lines(), ["b"]);
    assert!(!editor.modified() && !editor.disk_changed());
}

#[test]
fn the_file_written_here_is_not_a_change_on_disk() {
    let mut editor = editor_at("a", at(0, 1));
    editor.type_text("!");
    editor.written();
    assert_eq!(editor.read_again("a!"), None);
    assert!(!editor.disk_changed());
}

#[test]
fn writing_over_a_file_changed_since_it_was_read_waits() {
    let mut editor = editor_at("a", at(0, 1));
    editor.type_text("!");
    assert!(!editor.may_write_over("other"));
    assert!(editor.disk_changed());
}
