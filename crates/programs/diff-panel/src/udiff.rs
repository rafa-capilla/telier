//! Unified diffs, as git and `diff -u` write them: parsing into files, hunks
//! and lines, and the rows the panel shows.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Modified,
    Added,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    /// Where it came from, if it was renamed.
    pub old_path: Option<String>,
    pub status: Status,
    pub binary: bool,
    pub hunks: Vec<Hunk>,
}

impl File {
    /// Lines added and removed.
    pub fn counts(&self) -> (usize, usize) {
        let lines = self.hunks.iter().flat_map(|hunk| &hunk.lines);
        lines.fold((0, 0), |(added, removed), line| match line.kind {
            Kind::Added => (added + 1, removed),
            Kind::Removed => (added, removed + 1),
            Kind::Context => (added, removed),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// The `@@ … @@` line, with the context git adds after it.
    pub header: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
    /// Line number on the old side, if it is there.
    pub old: Option<u32>,
    /// Line number on the new side, if it is there.
    pub new: Option<u32>,
}

/// `-12,3 +14,5` from a hunk header: (old start, old count, new start, new count).
fn hunk_range(header: &str) -> Option<(u32, u32, u32, u32)> {
    let mut parts = header.strip_prefix("@@ ")?.split(' ');
    let side = |part: Option<&str>, sign: char| -> Option<(u32, u32)> {
        let numbers = part?.strip_prefix(sign)?;
        match numbers.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((numbers.parse().ok()?, 1)),
        }
    };
    let (old_start, old_count) = side(parts.next(), '-')?;
    let (new_start, new_count) = side(parts.next(), '+')?;
    Some((old_start, old_count, new_start, new_count))
}

/// The path in a `---` or `+++` line, without git's `a/` or `b/` and without
/// the timestamp `diff -u` adds after a tab. `None` for `/dev/null`.
fn header_path(rest: &str, git: bool, prefix: &str) -> Option<String> {
    let path = rest.split('\t').next().unwrap_or(rest);
    if path == "/dev/null" {
        return None;
    }
    let path = if git { path.strip_prefix(prefix).unwrap_or(path) } else { path };
    Some(path.to_string())
}

/// The paths in `diff --git a/X b/Y`. With spaces in them it is ambiguous;
/// the `---`/`+++` lines, when there are any, say it better.
fn git_paths(rest: &str) -> (String, String) {
    // Same path on both sides: "a/P b/P".
    let length = rest.len();
    if length % 2 == 1 && length > 5 {
        // `get`, because the middle may fall inside a character.
        let (first_half, second_half) = (rest.get(..length / 2), rest.get(length.div_ceil(2)..));
        if let (Some(old_path), Some(new_path)) =
            (first_half.and_then(|half| half.strip_prefix("a/")), second_half.and_then(|half| half.strip_prefix("b/")))
        {
            if old_path == new_path {
                return (old_path.to_string(), new_path.to_string());
            }
        }
    }
    match rest.rsplit_once(" b/") {
        Some((old_path, new_path)) => {
            (old_path.strip_prefix("a/").unwrap_or(old_path).to_string(), new_path.to_string())
        }
        None => (rest.to_string(), rest.to_string()),
    }
}

fn new_file(path: String) -> File {
    File { path, old_path: None, status: Status::Modified, binary: false, hunks: Vec::new() }
}

/// Parses a unified diff. What it does not understand is skipped.
pub fn parse(text: &str) -> Vec<File> {
    let mut parser = Parser::default();
    for raw in text.lines() {
        if parser.in_hunk() && parser.hunk_line(raw) {
            continue;
        }
        if !raw.starts_with('\\') {
            parser.header_line(raw);
        }
    }
    parser.finish()
}

/// Where the parser is: the files so far, and in a hunk, how many lines
/// are still to come on each side and their numbers.
#[derive(Default)]
struct Parser {
    files: Vec<File>,
    /// The diff is git's (`diff --git`), whose headers differ a little.
    git: bool,
    old_left: u32,
    new_left: u32,
    old_number: u32,
    new_number: u32,
}

impl Parser {
    fn in_hunk(&self) -> bool {
        self.old_left > 0 || self.new_left > 0
    }

    /// A line inside a hunk; false if it turned out to be a header (the
    /// hunk was shorter than it said).
    fn hunk_line(&mut self, raw: &str) -> bool {
        let Some(hunk) = self.files.last_mut().and_then(|file| file.hunks.last_mut()) else { return false };
        // Some tools drop the space of an empty context line.
        let (kind, body) = match raw.chars().next() {
            Some('+') => (Kind::Added, &raw[1..]),
            Some('-') => (Kind::Removed, &raw[1..]),
            Some(' ') => (Kind::Context, &raw[1..]),
            None => (Kind::Context, ""),
            // "\ No newline at end of file"
            Some('\\') => return true,
            Some(_) => {
                (self.old_left, self.new_left) = (0, 0);
                return false;
            }
        };
        let (old, new) = match kind {
            Kind::Added => (None, Some(self.new_number)),
            Kind::Removed => (Some(self.old_number), None),
            Kind::Context => (Some(self.old_number), Some(self.new_number)),
        };
        if old.is_some() {
            self.old_number += 1;
            self.old_left = self.old_left.saturating_sub(1);
        }
        if new.is_some() {
            self.new_number += 1;
            self.new_left = self.new_left.saturating_sub(1);
        }
        hunk.lines.push(Line { kind, text: body.replace('\t', "    "), old, new });
        true
    }

    /// A line outside hunks: the headers of a file or of a hunk.
    fn header_line(&mut self, raw: &str) {
        if let Some(rest) = raw.strip_prefix("diff --git ") {
            self.git = true;
            let (old_path, new_path) = git_paths(rest);
            let mut file = new_file(new_path.clone());
            if old_path != new_path {
                file.old_path = Some(old_path);
            }
            self.files.push(file);
        } else if let Some(rest) = raw.strip_prefix("--- ") {
            // Outside git, `---` starts a file; inside, it follows `diff --git`.
            let starts = !self.git || self.files.last().is_none_or(|file| !file.hunks.is_empty());
            if starts {
                self.files.push(new_file(String::new()));
            }
            let file = self.files.last_mut().expect("just pushed");
            match header_path(rest, self.git, "a/") {
                Some(path) if file.path.is_empty() => file.path = path,
                Some(_) => {}
                None => file.status = Status::Added,
            }
        } else if let Some(rest) = raw.strip_prefix("+++ ") {
            let Some(file) = self.files.last_mut() else { return };
            match header_path(rest, self.git, "b/") {
                Some(path) => file.path = path,
                None => file.status = Status::Deleted,
            }
        } else if raw.starts_with("@@ ") {
            let (Some(file), Some((old_start, old_count, new_start, new_count))) =
                (self.files.last_mut(), hunk_range(raw))
            else {
                return;
            };
            (self.old_number, self.new_number, self.old_left, self.new_left) =
                (old_start, new_start, old_count, new_count);
            file.hunks.push(Hunk { header: raw.to_string(), lines: Vec::new() });
        } else if let Some(file) = self.files.last_mut() {
            if raw.starts_with("new file mode") {
                file.status = Status::Added;
            } else if raw.starts_with("deleted file mode") {
                file.status = Status::Deleted;
            } else if let Some(path) = raw.strip_prefix("rename from ") {
                file.status = Status::Renamed;
                file.old_path = Some(path.to_string());
            } else if let Some(path) = raw.strip_prefix("rename to ") {
                file.status = Status::Renamed;
                file.path = path.to_string();
            } else if raw.starts_with("Binary files ") || raw == "GIT binary patch" {
                file.binary = true;
            }
        }
    }

    /// A file with an old path and no other change was renamed.
    fn finish(mut self) -> Vec<File> {
        for file in &mut self.files {
            if file.status == Status::Modified && file.old_path.is_some() {
                file.status = Status::Renamed;
            }
        }
        self.files
    }
}

/// One row of the diff of a file: a hunk's header, or a line of a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Hunk(usize),
    Line(usize, usize),
}

pub fn rows(file: &File) -> Vec<Row> {
    let mut out = Vec::new();
    for (hunk_index, hunk) in file.hunks.iter().enumerate() {
        out.push(Row::Hunk(hunk_index));
        out.extend((0..hunk.lines.len()).map(|line_index| Row::Line(hunk_index, line_index)));
    }
    out
}

/// The next row after `from` (or the previous one before it, going back)
/// that `is` picks, if there is one.
pub fn seek(rows: &[Row], from: usize, forward: bool, is: impl Fn(Row) -> bool) -> Option<usize> {
    if forward {
        (from + 1..rows.len()).find(|&index| is(rows[index]))
    } else {
        (0..from.min(rows.len())).rev().find(|&index| is(rows[index]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIT: &str = "\
diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,4 +1,4 @@ fn main() {
 one
-two
+TWO
 three

@@ -10,2 +10,3 @@
 ten
+ten and a half
 eleven
\\ No newline at end of file
diff --git a/new file.txt b/new file.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/new file.txt
@@ -0,0 +1 @@
+hello
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/old.rs b/new.rs
similarity index 90%
rename from old.rs
rename to new.rs
diff --git a/logo.png b/logo.png
index 4444444..5555555 100644
Binary files a/logo.png and b/logo.png differ
";

    #[test]
    fn git_diff() {
        let files = parse(GIT);
        let names: Vec<_> = files.iter().map(|file| (file.path.as_str(), file.status, file.binary)).collect();
        assert_eq!(
            names,
            [
                ("src/a.rs", Status::Modified, false),
                ("new file.txt", Status::Added, false),
                ("gone.txt", Status::Deleted, false),
                ("new.rs", Status::Renamed, false),
                ("logo.png", Status::Modified, true),
            ]
        );
        let first = &files[0];
        assert_eq!(first.hunks.len(), 2);
        assert_eq!(first.counts(), (2, 1));
        let lines = &first.hunks[0].lines;
        assert_eq!(
            (lines[1].kind, lines[1].text.as_str(), lines[1].old, lines[1].new),
            (Kind::Removed, "two", Some(2), None)
        );
        assert_eq!((lines[2].kind, lines[2].old, lines[2].new), (Kind::Added, None, Some(2)));
        // The empty context line, without its space.
        assert_eq!((lines[4].kind, lines[4].old, lines[4].new), (Kind::Context, Some(4), Some(4)));
        assert_eq!(first.hunks[1].lines[2].new, Some(12));
        assert_eq!(files[3].old_path.as_deref(), Some("old.rs"));
        assert_eq!(files[2].hunks[0].lines[0].old, Some(1));
    }

    #[test]
    fn plain_unified_diff() {
        let text = "\
--- a.txt\t2026-11-25 10:00:00
+++ b.txt\t2026-11-25 10:01:00
@@ -1,2 +1,2 @@
--- not a header
+++ not a header either
 same
";
        let files = parse(text);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "b.txt");
        let kinds: Vec<_> = files[0].hunks[0].lines.iter().map(|line| (line.kind, line.text.as_str())).collect();
        assert_eq!(
            kinds,
            [(Kind::Removed, "-- not a header"), (Kind::Added, "++ not a header either"), (Kind::Context, "same")]
        );
    }

    #[test]
    fn paths_and_ranges() {
        assert_eq!(git_paths("a/x y b/x y"), ("x y".into(), "x y".into()));
        assert_eq!(git_paths("a/old b/new"), ("old".into(), "new".into()));
        // The middle inside a character must not panic.
        assert_eq!(git_paths("a/ñ b/ño"), ("ñ".into(), "ño".into()));
        assert_eq!(hunk_range("@@ -3 +4,0 @@ ctx"), Some((3, 1, 4, 0)));
        assert_eq!(hunk_range("@@ nonsense"), None);
    }

    #[test]
    fn rows_and_seek() {
        let files = parse(GIT);
        let listed = rows(&files[0]);
        assert_eq!(listed[0], Row::Hunk(0));
        assert_eq!(listed[1], Row::Line(0, 0));
        let hunk = |row| matches!(row, Row::Hunk(_));
        let second = seek(&listed, 0, true, hunk).unwrap();
        assert_eq!(listed[second], Row::Hunk(1));
        assert_eq!(seek(&listed, second, false, hunk), Some(0));
        assert_eq!(seek(&listed, 0, false, hunk), None);
        assert_eq!(listed.len(), 2 + 5 + 3);
        assert!(rows(&files[3]).is_empty());
    }
}
