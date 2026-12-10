//! Where a line goes when the text changes under it, so that what is shown
//! and the cursor stay with their lines when a file is read again.

/// Where line `line` of `old` is in `new`. The lines that are the same at
/// the start stay where they are, and those the same at the end move with
/// it; one in the part between, which changed, stays as far into that part
/// as the new one reaches.
pub fn line_after_change(old: &[String], new: &[String], line: usize) -> usize {
    let same_start = old.iter().zip(new).take_while(|(before, after)| before == after).count();
    let room = old.len().min(new.len()) - same_start;
    let same_end =
        old.iter().rev().zip(new.iter().rev()).take(room).take_while(|(before, after)| before == after).count();
    let last = new.len().saturating_sub(1);
    if line < same_start || old.is_empty() {
        return line.min(last);
    }
    if line >= old.len().saturating_sub(same_end) {
        return (line + new.len()).saturating_sub(old.len()).min(last);
    }
    let changed_in_new = new.len() - same_end - same_start;
    (same_start + (line - same_start).min(changed_in_new.saturating_sub(1))).min(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.chars().map(String::from).collect()
    }

    #[test]
    fn a_line_before_a_change_stays() {
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abcXdef"), 1), 1);
    }

    #[test]
    fn a_line_after_a_change_moves_with_it() {
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abcXYdef"), 4), 6);
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abef"), 5), 3);
    }

    #[test]
    fn a_line_in_the_change_stays_inside_it() {
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abXef"), 2), 2);
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abXef"), 3), 2);
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abXYZef"), 3), 3);
    }

    #[test]
    fn a_removed_part_takes_its_lines_to_where_it_was() {
        assert_eq!(line_after_change(&lines("abcdef"), &lines("abef"), 2), 2);
    }

    #[test]
    fn repeated_lines_are_not_counted_twice() {
        assert_eq!(line_after_change(&lines("aaa"), &lines("aaaa"), 2), 2);
        assert_eq!(line_after_change(&lines("aaaa"), &lines("aa"), 3), 1);
    }

    #[test]
    fn an_emptied_text_keeps_the_first_line() {
        assert_eq!(line_after_change(&lines("abc"), &[], 2), 0);
        assert_eq!(line_after_change(&[], &lines("abc"), 0), 0);
    }
}
