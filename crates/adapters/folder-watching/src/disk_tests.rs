//! The tree with the real disk: thousands of changes, and at the end it is
//! what the disk has.

use crate::clock::SystemClock;
use crate::lanes::ThreadLanes;
use crate::mailbox::Mailbox;
use crate::reading::{list, look};
use files_core::ports::{DiskLanes, Operation, Ports};
use files_core::session::{Event, Session};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A link to a folder; where the system does not let make one, or the disk
/// does not say it is one, the test has nothing to do.
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    make_link(to, at)?;
    let folder = at.parent().expect("a folder");
    let is_link = list(folder)?.entries().iter().any(|entry| folder.join(&entry.name) == at && entry.kind.is_link());
    if is_link {
        Ok(())
    } else {
        Err(std::io::Error::other("the disk does not say that it is a link"))
    }
}

fn make_link(to: &Path, at: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(to, at);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_dir(to, at);
}

/// A folder of its own in `target`, which goes with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        // Elsewhere if asked, to test another disk, or away from where it was
        // built.
        let place = std::env::var_os("TELIER_TEST_FOLDER")
            .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target"), PathBuf::from);
        let folder = fs::canonicalize(place).expect("the folder for the tests");
        let folder = folder.join(format!("folder-watching-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("a folder for the test");
        Self(folder)
    }

    fn path(&self, inside: &str) -> PathBuf {
        self.0.join(inside)
    }

    fn make_folder(&self, inside: &str) {
        fs::create_dir(self.path(inside)).expect("a new folder");
    }

    fn make_file(&self, inside: &str) {
        fs::write(self.path(inside), "text").expect("a new file");
    }

    fn rename(&self, from: &str, to: &str) {
        // On Windows, not while something below is being read, which is soon
        // over: what may not happen is that it never can.
        let start = Instant::now();
        while let Err(error) = fs::rename(self.path(from), self.path(to)) {
            let may_wait = cfg!(windows) && start.elapsed() < Duration::from_secs(5);
            assert!(may_wait, "cannot rename {from} to {to}: {error}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Bench {
    session: Session,
    mailbox: Mailbox,
}

impl Bench {
    fn new(root: &Folder) -> Self {
        let mailbox = Mailbox::new(|| {});
        let ports = Ports { lanes: Box::new(ThreadLanes::new(mailbox.clone())), clock: Box::new(SystemClock::new()) };
        Self { session: Session::new(root.0.clone(), ports), mailbox }
    }

    fn step(&mut self) {
        std::thread::sleep(Duration::from_millis(1));
        self.session.handle(self.mailbox.take());
    }

    fn shown(&self) -> Vec<PathBuf> {
        self.session.rows().iter().map(|row| row.path.clone()).collect()
    }

    /// What the disk has in the folders unfolded.
    fn on_disk(&self) -> Vec<PathBuf> {
        fn add(folder: &Path, session: &Session, paths: &mut Vec<PathBuf>) {
            paths.push(folder.to_path_buf());
            if !session.tree().is_unfolded(folder) {
                return;
            }
            let Ok(listing) = list(folder) else { return };
            let listing = listing.with_kinds(&look(folder, listing.to_look_at()));
            for entry in listing.entries() {
                let path = folder.join(&entry.name);
                if entry.kind.unfolds() {
                    add(&path, session, paths);
                } else {
                    paths.push(path);
                }
            }
        }
        let mut paths = Vec::new();
        add(self.session.tree().root(), &self.session, &mut paths);
        paths
    }

    /// Until the tree is what the disk has; fails if it never is.
    fn settle(&mut self) {
        let start = Instant::now();
        while self.shown() != self.on_disk() {
            assert!(start.elapsed() < Duration::from_secs(20), "the tree is not what the disk has");
            self.step();
        }
    }

    fn unfold(&mut self, path: PathBuf) {
        // A link is only known to go to a folder once it is followed.
        let start = Instant::now();
        while !self.session.rows().iter().any(|row| row.path == path && row.kind.unfolds()) {
            assert!(start.elapsed() < Duration::from_secs(20), "{} does not unfold", path.display());
            self.step();
        }
        self.session.unfold(&path);
        assert!(self.session.tree().is_unfolded(&path), "{} is not shown", path.display());
        self.settle();
    }
}

#[test]
fn thousands_of_changes() {
    let root = Folder::new("thousands");
    for folder in ["one", "two", "two/inside"] {
        root.make_folder(folder);
    }
    let mut bench = Bench::new(&root);
    bench.settle();
    for folder in ["one", "two", "two/inside"] {
        bench.unfold(root.path(folder));
    }
    for number in 0..3000 {
        let folder = ["one", "two", "two/inside"][number % 3];
        let file = format!("{folder}/file-{number}");
        root.make_file(&file);
        match number % 7 {
            0 => fs::remove_file(root.path(&file)).expect("removed"),
            1 => root.rename(&file, &format!("one/moved-{number}")),
            2 => root.make_folder(&format!("{folder}/folder-{number}")),
            _ => {}
        }
        if number % 50 == 0 {
            bench.step();
        }
    }
    bench.settle();
}

#[test]
fn folders_replaced_while_unfolded() {
    let root = Folder::new("replaced");
    root.make_folder("a");
    root.make_folder("a/b");
    let mut bench = Bench::new(&root);
    bench.settle();
    bench.unfold(root.path("a"));
    bench.unfold(root.path("a/b"));
    for number in 0..200 {
        match number % 3 {
            // Built aside and put in its place, as a checkout may do.
            0 => {
                root.make_folder("new");
                root.make_folder("new/b");
                root.rename("a", &format!("old-{number}"));
                root.rename("new", "a");
            }
            1 => {
                fs::remove_dir_all(root.path("a")).expect("removed");
                root.make_folder("a");
                root.make_folder("a/b");
            }
            _ => {
                root.rename("a/b", &format!("a/old-{number}"));
                root.make_folder("a/b");
            }
        }
        if number % 4 == 0 {
            bench.step();
        }
        root.make_file(&format!("a/b/file-{number}"));
        if number % 10 == 9 {
            bench.settle();
        }
    }
    bench.settle();
    // And what is there now is what is watched.
    root.make_file("a/b/last");
    bench.settle();
}

#[test]
fn the_same_folder_unfolded_by_two_paths() {
    let root = Folder::new("links");
    root.make_folder("real");
    if link(&root.path("real"), &root.path("link")).is_err() {
        return;
    }
    let mut bench = Bench::new(&root);
    bench.settle();
    bench.unfold(root.path("real"));
    bench.unfold(root.path("link"));
    root.make_file("real/one");
    bench.settle();
    // One of the two folded, the other is still watched.
    bench.session.fold(&root.path("real"));
    root.make_file("real/two");
    bench.settle();
}

#[test]
fn a_link_to_a_folder_above_hangs_nothing() {
    let root = Folder::new("cycle");
    root.make_folder("a");
    if link(&root.0, &root.path("a/up")).is_err() {
        return;
    }
    let mut bench = Bench::new(&root);
    bench.settle();
    for folder in ["a", "a/up", "a/up/a", "a/up/a/up"] {
        bench.unfold(root.path(folder));
    }
    root.make_file("a/file");
    bench.settle();
}

#[test]
fn reading_gives_no_notices() {
    let root = Folder::new("quiet");
    root.make_folder("a");
    root.make_file("file");
    let mailbox = Mailbox::new(|| {});
    let mut lanes = ThreadLanes::new(mailbox.clone());
    for number in 0..50 {
        lanes.start(0, number, Operation::Read { folder: root.0.clone(), watch: number == 0 });
        // What is written in a file is not the tree's either.
        fs::write(root.path("file"), number.to_string()).expect("written");
    }
    std::thread::sleep(Duration::from_millis(300));
    let events = mailbox.take();
    assert!(events.iter().all(|event| matches!(event, Event::Done(_))), "{events:?}");
    assert_eq!(events.len(), 50);
    // It was watching; a disk of the network may say nothing even so.
    if network().is_some() {
        return;
    }
    root.make_file("new");
    let start = Instant::now();
    while mailbox.take().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20), "no notice");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// With the disk of the tests being one of the network: the same folder by
/// another way, which its watcher does not see, as another machine would
/// change it, and how to make it hang and answer again.
fn network() -> Option<(PathBuf, String, String)> {
    let variable = |name: &str| std::env::var(format!("TELIER_TEST_{name}")).ok();
    Some((variable("BEHIND")?.into(), variable("HANG")?, variable("RESUME")?))
}

fn run(command: &str) {
    let mut parts = command.split_whitespace();
    let program = parts.next().expect("a program");
    assert!(std::process::Command::new(program).args(parts).status().expect("a command").success(), "{command}");
}

/// Nothing of what is unfolded may be kept from changing its name or going.
#[test]
fn what_is_watched_can_be_renamed_and_removed() {
    let root = Folder::new("free");
    for folder in ["a", "a/b", "a/b/c"] {
        root.make_folder(folder);
    }
    let mut bench = Bench::new(&root);
    for folder in ["a", "a/b", "a/b/c"] {
        bench.unfold(root.path(folder));
    }
    root.rename("a", "renamed");
    root.rename("renamed/b", "renamed/other");
    bench.settle();
    fs::remove_dir_all(root.path("renamed")).expect("removed");
    root.make_folder("a");
    root.make_folder("a/b");
    bench.settle();
    root.make_file("a/b/new");
    bench.settle();
}

/// With a folder here and one in the network, until it is right or fails.
#[test]
fn a_network_folder_that_is_changed_from_another_machine_and_hangs() {
    let Some((behind, hang, resume)) = network() else { return };
    let network = Folder::new("network");
    let behind = behind.join(network.0.file_name().expect("a name"));
    let local_place = std::env::temp_dir().join(format!("telier-network-test-{}", std::process::id()));
    fs::create_dir_all(&local_place).expect("a folder for the test");
    let local = Folder(fs::canonicalize(local_place).expect("there"));
    if link(&network.0, &local.path("network")).is_err() {
        return;
    }
    local.make_folder("here");
    let mut bench = Bench::new(&local);
    for folder in ["network", "here"] {
        bench.unfold(local.path(folder));
    }
    let until_shown = |bench: &mut Bench, path: PathBuf, limit: u64| {
        let start = Instant::now();
        while !bench.shown().contains(&path) {
            assert!(start.elapsed() < Duration::from_secs(limit), "{} is not shown", path.display());
            bench.step();
        }
        start.elapsed()
    };
    fs::write(behind.join("from-behind"), "text").expect("written from behind");
    let took = until_shown(&mut bench, local.path("network/from-behind"), 120);
    println!("changed from another machine: shown after {took:?}");
    run(&hang);
    let start = Instant::now();
    while !bench.session.rows().iter().any(|row| row.problem.is_some()) && start.elapsed() < Duration::from_secs(90) {
        bench.step();
    }
    let says_so = bench.session.rows().iter().any(|row| row.problem.is_some());
    println!("hung: says so {says_so} after {:?}", start.elapsed());
    local.make_file("here/new");
    let shown = Instant::now();
    while !bench.shown().contains(&local.path("here/new")) && shown.elapsed() < Duration::from_secs(10) {
        bench.step();
    }
    let took = shown.elapsed();
    let is_shown = bench.shown().contains(&local.path("here/new"));
    println!("hung: what is here is shown {is_shown} after {took:?}");
    run(&resume);
    assert!(says_so && is_shown);
    let start = Instant::now();
    while bench.session.rows().iter().any(|row| row.problem.is_some()) {
        assert!(start.elapsed() < Duration::from_secs(180), "it does not come back");
        bench.step();
    }
    println!("it came back after {:?}", start.elapsed());
}
