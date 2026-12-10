//! Each point of keeping up with the disk, with a disk in memory.

use super::fake_disk::{plain, Disk, SharedDisk};
use super::*;
use crate::following::{MOST_LANES, PAUSE, POLL, POLL_SHARE, SLOW};
use crate::listing::EntryKind;
use std::cell::RefMut;

struct Bench {
    disk: SharedDisk,
    session: Session,
}

/// A tree of `/p`, with `paths` inside (folders end in `/`), not read yet.
fn unread_bench(paths: &[&str]) -> Bench {
    let disk = SharedDisk::default();
    disk.0.borrow_mut().make_folder("/p");
    for path in paths {
        match path.strip_suffix('/') {
            Some(folder) => disk.0.borrow_mut().make_folder(folder),
            None => disk.0.borrow_mut().make_file(path),
        }
    }
    let session = Session::new("/p".into(), disk.ports());
    Bench { disk, session }
}

/// The same, read.
fn bench(paths: &[&str]) -> Bench {
    let mut bench = unread_bench(paths);
    bench.settle();
    bench.disk().take_log();
    bench
}

impl Bench {
    fn disk(&self) -> RefMut<'_, Disk> {
        self.disk.0.borrow_mut()
    }

    fn deliver(&mut self) -> bool {
        let notices: Vec<Event> = self.disk().notices.drain(..).map(Event::Notice).collect();
        self.session.handle(notices)
    }

    /// Does the first operation that can be done and hands it over.
    fn read(&mut self) -> bool {
        let done = self.disk().work().expect("something to do");
        self.session.handle([Event::Done(done)])
    }

    /// Does everything that can be done now.
    fn work(&mut self) {
        loop {
            let done = self.disk().work();
            let Some(done) = done else { return };
            self.session.handle([Event::Done(done)]);
        }
    }

    fn advance(&mut self, time: Duration) -> bool {
        self.disk().now += time;
        self.session.handle([])
    }

    /// Until there is nothing to do, and the pauses are over.
    fn settle(&mut self) {
        for _ in 0..20 {
            self.deliver();
            self.work();
            self.advance(PAUSE);
        }
        // What was due just now, and its pause.
        self.work();
        self.advance(PAUSE);
    }

    /// The reading after the pause, which shows what the last one found new.
    fn confirm(&mut self) {
        self.advance(PAUSE);
        self.work();
    }

    fn unfold(&mut self, folder: &str) {
        self.session.unfold(Path::new(folder));
        self.settle();
        self.disk().take_log();
    }

    fn shown(&self) -> Vec<String> {
        self.session.rows().iter().map(|row| plain(&row.path)).collect()
    }

    fn selected(&self) -> String {
        plain(self.session.tree().selected())
    }

    fn log(&self) -> Vec<String> {
        self.disk().take_log()
    }
}

#[test]
fn only_what_is_unfolded_is_watched_and_read() {
    let mut bench = unread_bench(&["/p/a/", "/p/a/inside/", "/p/file.txt"]);
    assert_eq!(bench.log(), ["0: watch and read /p"]);
    bench.work();
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/file.txt"]);
    bench.session.unfold(Path::new("/p/a"));
    assert_eq!(bench.log(), ["0: watch and read /p/a"]);
    bench.work();
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/a/inside", "/p/file.txt"]);
    bench.session.fold(Path::new("/p/a"));
    assert_eq!(bench.log(), ["0: unwatch /p/a"]);
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/file.txt"]);
}

#[test]
fn the_first_change_is_read_at_once_and_the_next_after_the_pause() {
    let mut bench = bench(&[]);
    bench.advance(POLL);
    bench.work();
    bench.advance(PAUSE);
    bench.log();
    bench.disk().make_file("/p/one.txt");
    bench.deliver();
    assert_eq!(bench.log(), ["0: read /p"]);
    assert!(!bench.read(), "what is new waits for another reading");
    bench.disk().make_file("/p/two.txt");
    bench.deliver();
    assert!(bench.log().is_empty());
    let now = bench.disk().now;
    assert_eq!(bench.session.next_due(), Some(now + PAUSE));
    bench.advance(PAUSE - Duration::from_millis(1));
    assert!(bench.log().is_empty());
    bench.advance(Duration::from_millis(1));
    assert_eq!(bench.log(), ["0: read /p"]);
    bench.read();
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/one.txt", "/p/two.txt"]);
}

#[test]
fn a_notice_during_a_reading_leaves_another_pending() {
    let mut bench = bench(&[]);
    bench.disk().make_file("/p/one.txt");
    bench.deliver();
    let early = bench.disk().work().unwrap();
    bench.disk().make_file("/p/two.txt");
    bench.deliver();
    bench.session.handle([Event::Done(early)]);
    bench.advance(PAUSE);
    bench.read();
    assert_eq!(bench.shown(), ["/p", "/p/one.txt"]);
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/one.txt", "/p/two.txt"]);
}

#[test]
fn what_is_new_is_shown_once_another_reading_finds_it() {
    let mut bench = bench(&["/p/old"]);
    bench.disk().make_folder("/p/lock");
    bench.disk().make_file("/p/stays");
    bench.deliver();
    bench.work();
    assert_eq!(bench.shown(), ["/p", "/p/old"]);
    // Gone before the next reading: never shown.
    bench.disk().remove("/p/lock");
    bench.deliver();
    bench.advance(PAUSE - Duration::from_millis(1));
    assert_eq!(bench.shown(), ["/p", "/p/old"]);
    bench.advance(Duration::from_millis(1));
    assert!(bench.read());
    assert_eq!(bench.shown(), ["/p", "/p/old", "/p/stays"]);
    // Without a notice, the next reading is due after the pause too.
    bench.disk().silent.insert("/p".into());
    bench.disk().make_file("/p/quiet");
    bench.advance(POLL);
    bench.work();
    assert_eq!(bench.shown(), ["/p", "/p/old", "/p/stays"]);
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/old", "/p/quiet", "/p/stays"]);
}

#[test]
fn reading_the_same_changes_nothing() {
    let mut bench = bench(&["/p/file"]);
    bench.disk().make_file("/p/file");
    assert!(!bench.deliver());
    assert!(!bench.read());
}

#[test]
fn a_replaced_folder_is_watched_again_with_what_is_unfolded_below() {
    let mut bench = bench(&["/p/a/", "/p/a/b/", "/p/a/b/old"]);
    bench.unfold("/p/a");
    bench.unfold("/p/a/b");
    // The whole of it, between two readings, with the same names, and the
    // old one still somewhere else.
    bench.disk().rename("/p/a", "/gone");
    bench.disk().make_folder("/p/a");
    bench.disk().make_folder("/p/a/b");
    bench.disk().make_file("/p/a/b/new");
    bench.settle();
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/a/b", "/p/a/b/new"]);
    let log = bench.log();
    let place = |what: &str| log.iter().rposition(|line| line == what).expect(what);
    assert!(place("0: watch and read /p/a") < place("0: watch and read /p/a/b"), "{log:?}");
    // And the new one is the one watched.
    bench.disk().make_file("/p/a/b/newer");
    bench.deliver();
    bench.work();
    bench.confirm();
    assert!(bench.shown().contains(&"/p/a/b/newer".to_string()));
}

#[test]
fn a_folder_that_comes_back_is_still_unfolded() {
    let mut bench = bench(&["/p/a/", "/p/a/file"]);
    bench.unfold("/p/a");
    bench.disk().remove("/p/a");
    bench.settle();
    assert_eq!(bench.shown(), ["/p"]);
    bench.disk().make_folder("/p/a");
    bench.disk().make_file("/p/a/other");
    bench.settle();
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/a/other"]);
}

#[test]
fn an_overflow_watches_and_reads_everything_again() {
    let mut bench = bench(&["/p/a/"]);
    bench.unfold("/p/a");
    bench.disk().make_file("/p/a/lost");
    bench.disk().notices.clear();
    bench.disk().notices.push_back(Notice::Overflow);
    bench.deliver();
    bench.work();
    let log = bench.log();
    for folder in ["/p", "/p/a"] {
        assert!(log.contains(&format!("0: watch and read {folder}")), "{log:?}");
    }
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/a/lost"]);
}

#[test]
fn what_cannot_be_watched_is_read_every_second_trying_again() {
    let mut bench = unread_bench(&[]);
    bench.disk().unwatchable.insert("/p".into());
    bench.work();
    bench.log();
    bench.disk().make_file("/p/file");
    bench.advance(POLL - Duration::from_millis(1));
    assert!(bench.log().is_empty());
    bench.advance(Duration::from_millis(1));
    assert_eq!(bench.log(), ["0: watch and read /p"]);
    // Once it can be, it is.
    bench.disk().unwatchable.clear();
    bench.work();
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/file"]);
    bench.log();
    bench.advance(POLL);
    assert_eq!(bench.log(), ["0: read /p"]);
}

#[test]
fn what_is_watched_and_says_nothing_is_read_every_second() {
    let mut bench = unread_bench(&[]);
    bench.disk().silent.insert("/p".into());
    bench.work();
    bench.disk().make_file("/p/file");
    assert!(bench.disk().notices.is_empty());
    bench.advance(POLL);
    bench.work();
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/file"]);
}

#[test]
fn what_takes_long_to_read_rests_longer() {
    let mut bench = unread_bench(&[]);
    let took = Duration::from_millis(500);
    bench.disk().now += took;
    bench.work();
    let now = bench.disk().now;
    assert_eq!(bench.session.next_due(), Some(now + took * POLL_SHARE));
}

#[test]
fn what_hangs_keeps_nobody_waiting() {
    let mut bench = bench(&["/p/local/", "/p/net/", "/p/net/inside/", "/p/net/inside/file"]);
    for folder in ["/p/local", "/p/net", "/p/net/inside"] {
        bench.unfold(folder);
    }
    let before = bench.shown();
    bench.disk().hung.insert("/p/net".into());
    bench.session.focus();
    bench.work();
    assert_eq!(bench.session.rows().iter().filter(|row| row.problem.is_some()).count(), 0);
    // Not before SLOW; and then it says so, with what it had still there.
    let since = bench.disk().now;
    assert_eq!(bench.session.next_due(), Some(since + SLOW));
    assert!(bench.advance(SLOW));
    bench.work();
    assert_eq!(bench.shown(), before);
    let problem = |bench: &Bench, path: &str| {
        let row = bench.session.rows().iter().find(|row| row.path == Path::new(path)).expect("a row");
        row.problem.clone()
    };
    assert_eq!(problem(&bench, "/p/net").as_deref(), Some("not responding"));
    // The rest goes on, watched in another lane, and at its pace.
    bench.settle();
    bench.disk().take_log();
    bench.disk().make_file("/p/local/new");
    bench.deliver();
    bench.work();
    bench.confirm();
    assert!(bench.shown().contains(&"/p/local/new".to_string()));
    assert!(bench.log().iter().all(|line| line.starts_with("1: ") && !line.contains("net")));
    // Folding and unfolding it takes no more lanes.
    bench.session.fold(Path::new("/p/net"));
    bench.session.unfold(Path::new("/p/net"));
    bench.settle();
    assert!(bench.log().iter().all(|line| !line.starts_with("2: ")));
    assert_eq!(problem(&bench, "/p/net").as_deref(), Some("not responding"));
    // It comes back, and everything is as it is.
    bench.disk().make_file("/p/net/inside/newer");
    bench.disk().hung.clear();
    bench.settle();
    assert_eq!(problem(&bench, "/p/net"), None);
    assert!(bench.shown().contains(&"/p/net/inside/newer".to_string()));
}

#[test]
fn an_old_reading_of_another_lane_is_left_out() {
    let mut bench = bench(&["/p/net/", "/p/a/"]);
    bench.unfold("/p/net");
    bench.disk().hung.insert("/p/net".into());
    bench.session.focus();
    bench.work();
    bench.advance(SLOW);
    bench.work();
    // Read in the second lane, and it arrives late.
    bench.session.unfold(Path::new("/p/a"));
    let late = bench.disk().work().unwrap();
    bench.session.fold(Path::new("/p/a"));
    bench.disk().hung.clear();
    bench.read();
    bench.session.unfold(Path::new("/p/a"));
    bench.disk().make_file("/p/a/new");
    bench.session.handle([Event::Done(late)]);
    bench.work();
    assert!(bench.shown().contains(&"/p/a/new".to_string()));
}

#[test]
fn what_was_watched_in_a_lane_that_gets_stuck_is_watched_in_another() {
    let mut bench = bench(&["/p/local/", "/p/net/"]);
    bench.unfold("/p/local");
    bench.unfold("/p/net");
    bench.disk().hung.insert("/p/net".into());
    bench.advance(POLL);
    bench.work();
    bench.log();
    bench.advance(SLOW);
    bench.work();
    let log = bench.log();
    for folder in ["/p", "/p/local"] {
        assert!(log.contains(&format!("1: watch and read {folder}")), "{log:?}");
    }
}

#[test]
fn a_folder_replaced_while_it_is_watched_is_watched_again() {
    let mut bench = bench(&["/p/a/"]);
    bench.session.unfold(Path::new("/p/a"));
    let done = bench.disk().work().unwrap();
    bench.disk().rename("/p/a", "/gone");
    bench.disk().make_folder("/p/a");
    bench.deliver();
    bench.session.handle([Event::Done(done)]);
    bench.log();
    bench.advance(PAUSE);
    bench.work();
    assert!(bench.log().contains(&"0: watch and read /p/a".to_string()));
}

#[test]
fn lanes_have_an_end() {
    let folders: Vec<String> = (0..MOST_LANES + 3).map(|number| format!("/p/{number:02}/")).collect();
    let paths: Vec<&str> = folders.iter().map(String::as_str).collect();
    let mut bench = bench(&paths);
    for path in &paths {
        bench.disk().hung.insert(path.trim_end_matches('/').into());
        bench.session.unfold(Path::new(path.trim_end_matches('/')));
    }
    for _ in 0..MOST_LANES + 5 {
        bench.work();
        bench.advance(SLOW);
    }
    let log = bench.log();
    assert!(log.iter().all(|line| !line.starts_with(&format!("{MOST_LANES}: "))));
    assert_eq!(bench.session.next_due(), None);
    bench.disk().hung.clear();
    for _ in 0..5 {
        bench.settle();
    }
    assert!(bench.session.rows().iter().all(|row| row.problem.is_none()));
}

#[test]
fn links_and_scripts_are_looked_at_apart_and_stay_as_they_were() {
    let mut bench = unread_bench(&["/p/link", "/p/other", "/p/run"]);
    bench.disk().links.extend(["/p/link".into(), "/p/other".into()]);
    bench.disk().linked_folders.insert("/p/link".into());
    bench.disk().scripts.insert("/p/run".into());
    bench.read();
    assert_eq!(bench.log(), ["0: watch and read /p", "0: look at what /p has"]);
    let kinds = |bench: &Bench| -> Vec<EntryKind> { bench.session.rows().iter().map(|row| row.kind).collect() };
    let (folder, link, file) = (EntryKind::Folder, EntryKind::Link, EntryKind::File);
    assert_eq!(kinds(&bench), [folder, link, link, file]);
    bench.read();
    let looked_at = [folder, EntryKind::LinkToFolder, link, EntryKind::Script];
    assert_eq!(kinds(&bench), looked_at);
    // Reading again changes nothing, neither before looking at them nor after.
    bench.advance(POLL);
    assert!(!bench.read());
    assert_eq!(kinds(&bench), looked_at);
    assert!(!bench.read());
    // It goes somewhere else now, and the script is no longer one.
    bench.disk().linked_folders.clear();
    bench.disk().scripts.clear();
    bench.advance(POLL);
    bench.work();
    assert_eq!(kinds(&bench), [folder, link, link, file]);
}

#[test]
fn the_focus_reads_everything_again() {
    let mut bench = bench(&[]);
    // The root moved and replaced, which nobody watches.
    bench.disk().rename("/p", "/moved");
    bench.disk().make_folder("/p");
    bench.disk().make_file("/p/new.txt");
    bench.disk().notices.clear();
    bench.log();
    bench.session.focus();
    bench.work();
    assert_eq!(bench.log(), ["0: watch and read /p"]);
    bench.confirm();
    assert_eq!(bench.shown(), ["/p", "/p/new.txt"]);
}

#[test]
fn an_old_reading_that_arrives_late_is_left_out() {
    let mut bench = bench(&["/p/a/", "/p/a/old"]);
    bench.session.unfold(Path::new("/p/a"));
    let late = bench.disk().work().unwrap();
    bench.session.fold(Path::new("/p/a"));
    bench.session.unfold(Path::new("/p/a"));
    bench.disk().remove("/p/a/old");
    bench.session.handle([Event::Done(late.clone())]);
    assert_eq!(bench.shown(), ["/p", "/p/a"]);
    bench.settle();
    assert!(!bench.session.handle([Event::Done(late)]));
    assert_eq!(bench.shown(), ["/p", "/p/a"]);
}

#[test]
fn what_cannot_be_read_says_so_in_its_row() {
    let mut bench = bench(&["/p/a/", "/p/a/file", "/p/b"]);
    bench.unfold("/p/a");
    bench.session.select(Path::new("/p/a/file"));
    bench.disk().unreadable.insert("/p/a".into());
    bench.session.focus();
    bench.settle();
    assert_eq!(bench.shown(), ["/p", "/p/a", "/p/b"]);
    assert_eq!(bench.session.rows()[1].problem.as_deref(), Some("cannot read it"));
    assert_eq!(bench.selected(), "/p/a");
}

#[test]
fn the_root_can_go_and_come_back() {
    let mut bench = bench(&["/p/a/", "/p/file"]);
    bench.disk().remove("/p");
    bench.settle();
    assert_eq!(bench.shown(), ["/p"]);
    assert!(bench.session.rows()[0].problem.is_some());
    bench.disk().make_folder("/p");
    bench.disk().make_file("/p/new");
    bench.advance(POLL);
    bench.settle();
    assert_eq!(bench.shown(), ["/p", "/p/new"]);
}

#[test]
fn the_selection_survives_reading_again() {
    let mut bench = bench(&["/p/b", "/p/c"]);
    bench.session.select(Path::new("/p/c"));
    bench.disk().make_file("/p/a");
    bench.settle();
    assert_eq!((bench.selected().as_str(), bench.session.selected_index()), ("/p/c", 3));
}

#[test]
fn a_selection_that_goes_passes_to_the_next_the_previous_or_the_folder() {
    let mut bench = bench(&["/p/a/", "/p/a/inside/", "/p/b", "/p/c"]);
    bench.unfold("/p/a");
    bench.session.select(Path::new("/p/b"));
    bench.disk().remove("/p/b");
    bench.settle();
    assert_eq!(bench.selected(), "/p/c");
    bench.disk().remove("/p/c");
    bench.settle();
    assert_eq!(bench.selected(), "/p/a");
    // Inside what goes.
    bench.session.select(Path::new("/p/a/inside"));
    bench.disk().remove("/p/a");
    bench.settle();
    assert_eq!(bench.selected(), "/p");
}

#[test]
fn a_selection_inside_what_is_folded_or_stops_being_a_folder() {
    let mut bench = bench(&["/p/a/", "/p/a/file"]);
    bench.unfold("/p/a");
    bench.session.select(Path::new("/p/a/file"));
    bench.disk().remove("/p/a");
    bench.disk().make_file("/p/a");
    bench.settle();
    assert_eq!((bench.selected().as_str(), bench.shown()), ("/p/a", vec!["/p".to_string(), "/p/a".to_string()]));
    bench.disk().remove("/p/a");
    bench.disk().make_folder("/p/a");
    bench.disk().make_file("/p/a/file");
    bench.settle();
    bench.session.select(Path::new("/p/a/file"));
    assert_eq!(bench.selected(), "/p/a/file");
    bench.session.fold(Path::new("/p/a"));
    assert_eq!(bench.selected(), "/p/a");
}
