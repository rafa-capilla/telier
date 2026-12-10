//! With repositories made for each test.

use super::*;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

struct Repository(PathBuf);

impl Repository {
    fn empty() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::SeqCst);
        let folder = std::env::temp_dir().join(format!("telier-history-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let repository = Self(folder);
        repository.git(&["init", "-q", "-b", "main"]);
        repository
    }

    /// main: one, two; side (from one): three; main merges side.
    fn merged() -> Self {
        let repository = Self::empty();
        repository.commit("one");
        repository.git(&["checkout", "-q", "-b", "side"]);
        repository.commit("three");
        repository.git(&["checkout", "-q", "main"]);
        repository.commit("two");
        repository.git(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
        repository
    }

    fn run(&self, arguments: &[&str], folder: &Path) -> std::process::Output {
        let output = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(["-c", "user.name=Someone", "-c", "user.email=someone@example.com", "-c", "commit.gpgsign=false"])
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        output
    }

    fn git(&self, arguments: &[&str]) -> String {
        String::from_utf8(self.run(arguments, &self.0).stdout).unwrap().trim_end().to_string()
    }

    fn commit(&self, subject: &str) {
        self.git(&["commit", "-q", "--allow-empty", "-m", subject]);
    }

    fn source(&self) -> Git {
        Git::new(self.0.clone())
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn subjects(source: &Git, query: &Query) -> Vec<String> {
    let page = source.history(query).unwrap().next(1000).unwrap();
    assert!(!page.has_more);
    page.commits.into_iter().map(|commit| commit.subject).collect()
}

fn names(state: &State) -> Vec<&str> {
    state.references.iter().map(|reference| reference.name.as_str()).collect()
}

#[test]
fn an_empty_repository() {
    let repository = Repository::empty();
    let source = repository.source();
    assert_eq!(source.state().unwrap(), State::default());
    assert_eq!(subjects(&source, &Query::All), Vec::<String>::new());
    std::fs::write(repository.0.join("new"), "x").unwrap();
    assert_eq!(source.state().unwrap().changes, 1);
}

#[test]
fn no_repository() {
    let folder = Repository::empty();
    std::fs::remove_dir_all(folder.0.join(".git")).unwrap();
    assert!(folder.source().state().unwrap_err().contains("not a git repository"));
    assert!(folder.source().history(&Query::All).is_err());
}

#[test]
fn branches_tags_and_merges() {
    let repository = Repository::merged();
    repository.git(&["tag", "light"]);
    repository.git(&["tag", "-a", "-m", "x", "heavy", "side"]);
    // Not of a commit.
    repository.git(&["tag", "tree", "HEAD^{tree}"]);
    let source = repository.source();
    let state = source.state().unwrap();
    assert_eq!(names(&state), ["HEAD", "refs/heads/main", "refs/heads/side", "refs/tags/heavy", "refs/tags/light"]);
    let target = |name: &str| state.references.iter().find(|one| one.name == name).unwrap().target.clone();
    assert_eq!(target("refs/tags/heavy"), target("refs/heads/side"));
    assert!(state.references[1].is_current && !state.references[0].is_current);
    let all = subjects(&source, &Query::All);
    assert_eq!((all.len(), all[0].as_str(), all[3].as_str()), (4, "merge", "one"));
    assert_eq!(subjects(&source, &Query::Reference("refs/heads/side".into())), ["three", "one"]);
    let page = source.history(&Query::All).unwrap().next(1).unwrap();
    assert!(page.has_more);
    let id = |name: &str| CommitId::new(&repository.git(&["rev-parse", name]));
    assert_eq!(page.commits[0].parents, [id("main^1"), id("side")]);
    assert_eq!(page.commits[0].author.name, "Someone");
    assert_eq!(page.commits[0].author.date.len(), "0000-00-00 00:00".len());
}

#[test]
fn by_pages() {
    let repository = Repository::merged();
    let mut history = repository.source().history(&Query::All).unwrap();
    let pages: Vec<(usize, bool)> = (0..3)
        .map(|_| {
            let page = history.next(2).unwrap();
            (page.commits.len(), page.has_more)
        })
        .collect();
    assert_eq!(pages, [(2, true), (2, false), (0, false)]);
}

#[test]
fn with_no_branch_checked_out() {
    let repository = Repository::merged();
    repository.git(&["checkout", "-q", "--detach"]);
    repository.commit("loose");
    let source = repository.source();
    assert!(source.state().unwrap().references[0].is_current);
    assert_eq!(subjects(&source, &Query::All)[0], "loose");
}

#[test]
fn a_shallow_clone() {
    let repository = Repository::merged();
    let clone = repository.0.join("clone");
    let origin = format!("file://{}", repository.0.display());
    repository.git(&["clone", "-q", "--depth", "1", &origin, &clone.to_string_lossy()]);
    let source = Git::new(clone);
    assert_eq!(subjects(&source, &Query::All), ["merge"]);
    // origin/HEAD only points to another.
    assert_eq!(names(&source.state().unwrap()), ["HEAD", "refs/heads/main", "refs/remotes/origin/main"]);
    assert_eq!(source.state().unwrap().references[1].upstream.as_deref(), Some("refs/remotes/origin/main"));
}

#[test]
fn a_worktree_and_a_bare_one() {
    let repository = Repository::merged();
    let (worktree, bare) = (repository.0.join("worktree"), repository.0.join("bare"));
    repository.git(&["worktree", "add", "-q", &worktree.to_string_lossy(), "side"]);
    let state = Git::new(worktree).state().unwrap();
    assert!(state.references.iter().any(|one| one.name == "refs/heads/side" && one.is_current));
    repository.git(&["clone", "-q", "--bare", &repository.0.to_string_lossy(), &bare.to_string_lossy()]);
    let source = Git::new(bare);
    assert_eq!((source.state().unwrap().changes, subjects(&source, &Query::All).len()), (0, 4));
}

#[test]
fn messages_that_are_not_text() {
    let repository = Repository::merged();
    let message = repository.0.join("message");
    std::fs::write(&message, b"bad \xff\xfe end").unwrap();
    repository.git(&["commit", "-q", "--allow-empty", "-F", &message.to_string_lossy()]);
    let all = subjects(&repository.source(), &Query::All);
    assert!(all.len() == 5 && all[0].starts_with("bad ") && all[0].ends_with(" end"), "{all:?}");
}

#[test]
fn a_reference_is_never_an_option() {
    let repository = Repository::merged();
    let written = repository.0.join("written");
    let name = format!("--output={}", written.display());
    let read = repository.source().history(&Query::Reference(name)).unwrap().next(10);
    assert!(read.is_err() && !written.exists());
}

#[test]
fn stopping() {
    let repository = Repository::merged();
    let source = repository.source();
    let mut history = source.history(&Query::All).unwrap();
    assert!(history.next(1).unwrap().has_more);
    source.stop_history();
    assert!(source.running.lock().unwrap().is_none());
    // Whatever was left is read, or it fails; it does not wait.
    let _ = history.next(100);
    drop(history);
    // And another one can be read.
    assert_eq!(subjects(&source, &Query::All).len(), 4);
}

#[test]
fn reading_changes_nothing() {
    let repository = Repository::merged();
    let index = repository.0.join(".git/index");
    let before = std::fs::metadata(&index).unwrap().modified().unwrap();
    repository.source().state().unwrap();
    assert_eq!(std::fs::metadata(&index).unwrap().modified().unwrap(), before);
}
