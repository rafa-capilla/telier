//! Random changes of the disk, with notices that arrive late, repeated, or
//! not at all if an overflow says so. At the end, the tree is what the disk
//! has.

use super::fake_disk::SharedDisk;
use super::*;
use crate::following::PAUSE;

/// A small generator (xorshift), so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// A random change; few names, so that they are taken again and again.
fn change(disk: &SharedDisk, random: &mut Random) {
    let disk = &mut *disk.0.borrow_mut();
    let name = |random: &mut Random| {
        let folder = ["/p", "/p/a", "/p/b", "/p/a/a", "/p/a/b", "/p/a/a/a"][random.below(6)];
        format!("{folder}/{}", ["a", "b", "c"][random.below(3)])
    };
    let path = name(random);
    let exists = disk.node(Path::new(&path)).is_some();
    let parent_is_folder = |path: &str, disk: &super::fake_disk::Disk| {
        matches!(Path::new(path).parent().and_then(|parent| disk.node(parent)), Some(Some(_)))
    };
    match random.below(10) {
        0..=3 if !exists && parent_is_folder(&path, disk) => disk.make_folder(&path),
        4 if !exists && parent_is_folder(&path, disk) => disk.make_file(&path),
        5 if exists => disk.remove(&path),
        6 if exists && matches!(disk.node(Path::new(&path)), Some(Some(_))) => {
            // Replaced by another of the same name.
            disk.remove(&path);
            disk.make_folder(&path);
        }
        8 | 9 if matches!(disk.node(Path::new(&path)), Some(Some(_))) => {
            // Moved out of the tree, with all it has inside, and another with
            // the same folders put in its place.
            let away = format!("/away-{}", disk.now.as_millis() * 1000 + random.below(1000) as u128);
            let inside = disk.folders_inside(&path);
            disk.rename(&path, &away);
            for folder in inside {
                disk.make_folder(&folder);
            }
        }
        7 if exists => {
            let to = name(random);
            let fits = disk.node(Path::new(&to)).is_none() && parent_is_folder(&to, disk);
            if fits && !Path::new(&to).starts_with(&path) {
                disk.rename(&path, &to);
            }
        }
        _ => {}
    }
}

/// Some of the notices waiting: in order, perhaps repeated, or all lost and
/// an overflow instead.
fn deliver(disk: &SharedDisk, session: &mut Session, random: &mut Random) {
    let mut arrived = Vec::new();
    {
        let disk = &mut *disk.0.borrow_mut();
        if random.below(20) == 0 && !disk.notices.is_empty() {
            disk.notices.clear();
            disk.notices.push_back(Notice::Overflow);
        }
        for _ in 0..random.below(4) {
            let Some(notice) = disk.notices.pop_front() else { break };
            for _ in 0..=random.below(2) {
                arrived.push(Event::Notice(notice.clone()));
            }
        }
    }
    session.handle(arrived);
}

/// Until the disk and the tree have nothing left to say, in less time than
/// it takes to read everything again: the notices have to be enough.
fn settle(disk: &SharedDisk, session: &mut Session) {
    for _ in 0..18 {
        let notices: Vec<Event> = disk.0.borrow_mut().notices.drain(..).map(Event::Notice).collect();
        session.handle(notices);
        loop {
            let done = disk.0.borrow_mut().work();
            let Some(done) = done else { break };
            session.handle([Event::Done(done)]);
        }
        disk.0.borrow_mut().now += PAUSE;
        session.handle([]);
    }
}

fn check(disk: &SharedDisk, session: &Session, seed: u64) {
    let open = session.tree().open_folders();
    let disk = disk.0.borrow();
    let mut expected = vec![PathBuf::from("/p")];
    fn add(
        folder: &Path,
        disk: &super::fake_disk::Disk,
        open: &std::collections::BTreeSet<PathBuf>,
        expected: &mut Vec<PathBuf>,
    ) {
        if !open.contains(folder) {
            return;
        }
        for entry in disk.list(folder).expect("an open folder").entries() {
            let path = folder.join(&entry.name);
            expected.push(path.clone());
            add(&path, disk, open, expected);
        }
    }
    add(Path::new("/p"), &disk, &open, &mut expected);
    let shown: Vec<PathBuf> = session.rows().iter().map(|row| row.path.clone()).collect();
    assert_eq!(shown, expected, "seed {seed}");
    assert!(shown.iter().any(|path| path == session.tree().selected()), "seed {seed}: the selection is not shown");
}

#[test]
fn the_tree_ends_like_the_disk() {
    for seed in 1..=3000 {
        let mut random = Random(seed * 0x9e37_79b9_7f4b);
        let disk = SharedDisk::default();
        disk.0.borrow_mut().make_folder("/p");
        let mut session = Session::new("/p".into(), disk.ports());
        // The operations done that did not arrive yet.
        let mut done: Vec<Done> = Vec::new();
        for _ in 0..120 {
            match random.below(10) {
                0..=3 => change(&disk, &mut random),
                4..=5 => deliver(&disk, &mut session, &mut random),
                6 => done.extend(disk.0.borrow_mut().work()),
                7 if !done.is_empty() => {
                    let arrived = done.remove(random.below(done.len()));
                    session.handle([Event::Done(arrived)]);
                }
                7 => {}
                8 => {
                    // Sometimes enough for what hangs to be noticed.
                    let time = if random.below(6) == 0 { 2500 } else { random.below(60) as u64 };
                    disk.0.borrow_mut().now += Duration::from_millis(time);
                    session.handle([]);
                    let folder = ["/p", "/p/a", "/p/b", "/p/a/a"][random.below(4)];
                    let hung = &mut disk.0.borrow_mut().hung;
                    if !hung.remove(Path::new(folder)) && random.below(4) == 0 {
                        hung.insert(folder.into());
                    }
                }
                _ => {
                    let row = session.rows()[random.below(session.rows().len())].path.clone();
                    session.select(&row);
                    if random.below(5) == 0 {
                        session.fold(&row);
                    } else {
                        session.unfold(&row);
                    }
                }
            }
        }
        disk.0.borrow_mut().hung.clear();
        session.handle(done.drain(..).map(Event::Done));
        settle(&disk, &mut session);
        check(&disk, &session, seed);
    }
}
