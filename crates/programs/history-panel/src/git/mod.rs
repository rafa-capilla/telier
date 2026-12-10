//! Reading a repository with the `git` of the user: their configuration
//! and their version. Only formats for machines, and never a shell.

use crate::worker::Reader;
use history_core::model::{CommitId, Reference, ReferenceKind};
use history_core::ports::{History, Page, Query, Source, State};
use parsing::{commit_of, reference_of, FIELDS};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

mod parsing;
#[cfg(test)]
mod tests;

type Running = Arc<Mutex<Option<Child>>>;

pub struct Git {
    folder: PathBuf,
    /// The one that gives the history.
    running: Running,
}

impl Git {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, running: Running::default() }
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new("git");
        command
            .arg("-C")
            .arg(&self.folder)
            .args(["--no-pager", "-c", "core.quotepath=off", "-c", "i18n.logOutputEncoding=UTF-8"])
            .args(["-c", "log.showSignature=false", "-c", "color.ui=false"])
            .args(arguments)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null());
        command
    }

    fn output(&self, arguments: &[&str]) -> Result<Vec<u8>, String> {
        let output = self.command(arguments).output().map_err(|error| format!("cannot run git: {error}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(first_line(&output.stderr))
        }
    }

    /// The branch checked out, by its whole name, and the commit at `HEAD`;
    /// neither has to be.
    fn head(&self) -> (Option<String>, Option<CommitId>) {
        let line = |arguments: &[&str]| {
            let output = self.output(arguments).ok()?;
            Some(String::from_utf8_lossy(&output).trim_end().to_string())
        };
        let branch = line(&["symbolic-ref", "-q", "HEAD"]);
        (branch, line(&["rev-parse", "--verify", "-q", "HEAD^{commit}"]).map(|id| CommitId::new(&id)))
    }

    fn references(&self) -> Result<Vec<Reference>, String> {
        const FORMAT: &str =
            "--format=%(refname)%00%(objecttype)%00%(objectname)%00%(*objecttype)%00%(*objectname)%00%(upstream)%00%(symref)";
        let listed = self.output(&["for-each-ref", FORMAT, "refs/heads", "refs/remotes", "refs/tags"])?;
        let (branch, head) = self.head();
        let mut references = Vec::new();
        references.extend(head.map(|target| Reference {
            name: "HEAD".into(),
            label: "HEAD".into(),
            kind: ReferenceKind::Head,
            target,
            upstream: None,
            is_current: branch.is_none(),
        }));
        for line in listed.split(|byte| *byte == b'\n') {
            references.extend(reference_of(&String::from_utf8_lossy(line), branch.as_deref()));
        }
        references.sort_by(|first, second| (first.kind, &first.name).cmp(&(second.kind, &second.name)));
        Ok(references)
    }

    /// How many files have changes; none without a working tree.
    fn changes(&self) -> Result<usize, String> {
        if self.output(&["rev-parse", "--is-inside-work-tree"])?.trim_ascii() != b"true" {
            return Ok(0);
        }
        let status = self.output(&["status", "--porcelain", "-z", "--no-renames", "--untracked-files=normal"])?;
        Ok(status.split(|byte| *byte == 0).filter(|entry| !entry.is_empty()).count())
    }
}

impl Source for Git {
    fn state(&self) -> Result<State, String> {
        Ok(State { references: self.references()?, changes: self.changes()? })
    }

    fn history(&self, query: &Query) -> Result<Box<dyn History>, String> {
        let chosen = match query {
            Query::All => {
                let references = self.references()?;
                if references.is_empty() {
                    return Ok(Box::new(Empty));
                }
                let has_head = references.iter().any(|reference| reference.kind == ReferenceKind::Head);
                let mut chosen = vec!["--branches", "--remotes", "--tags"];
                chosen.extend(has_head.then_some("HEAD"));
                chosen
            }
            Query::Reference(name) => vec!["--end-of-options", name.as_str()],
        };
        let mut command = self.command(&["log", "--topo-order", "-z", "--date=format-local:%Y-%m-%d %H:%M"]);
        command.args([
            "--no-show-signature",
            "--no-patch",
            "--format=tformat:%H%x00%P%x00%an%x00%ad%x00%cn%x00%cd%x00%s",
        ]);
        command.args(chosen).arg("--").stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| format!("cannot run git: {error}"))?;
        let output = child.stdout.take().ok_or("git has no output")?;
        // Read apart, so that git never waits for it.
        let mut errors = child.stderr.take().ok_or("git has no errors")?;
        let errors = std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = errors.read_to_end(&mut text);
            first_line(&text)
        });
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
        let running = self.running.clone();
        Ok(Box::new(Log { output: BufReader::new(output), errors: Some(errors), running }))
    }
}

impl Reader for Git {
    fn stop_history(&self) {
        stop(&self.running);
    }
}

fn stop(running: &Running) -> Option<bool> {
    let mut child = running.lock().unwrap_or_else(PoisonError::into_inner).take()?;
    let _ = child.kill();
    child.wait().ok().map(|status| status.success())
}

fn first_line(text: &[u8]) -> String {
    String::from_utf8_lossy(text).lines().next().unwrap_or("git failed").to_string()
}

/// The history of a repository with no commits.
struct Empty;

impl History for Empty {
    fn next(&mut self, _count: usize) -> Result<Page, String> {
        Ok(Page::default())
    }
}

struct Log {
    output: BufReader<ChildStdout>,
    /// What git says when it fails, when it ends.
    errors: Option<std::thread::JoinHandle<String>>,
    running: Running,
}

impl Log {
    /// The next commit, as its fields; `None` at the end.
    fn fields(&mut self) -> Result<Option<Vec<String>>, String> {
        let mut fields = Vec::with_capacity(FIELDS);
        while fields.len() < FIELDS {
            let mut field = Vec::new();
            self.output.read_until(0, &mut field).map_err(|error| format!("cannot read git: {error}"))?;
            if field.pop() != Some(0) {
                return Ok(None);
            }
            fields.push(String::from_utf8_lossy(&field).into_owned());
        }
        Ok(Some(fields))
    }

    fn has_more(&mut self) -> bool {
        self.output.fill_buf().is_ok_and(|next| !next.is_empty())
    }

    /// Git ended: whether it did well.
    fn finish(&mut self) -> Result<(), String> {
        let child = self.running.lock().unwrap_or_else(PoisonError::into_inner).take();
        let status = child.map(|mut child| child.wait());
        let error = self.errors.take().and_then(|errors| errors.join().ok()).unwrap_or_default();
        match status {
            Some(Ok(status)) if !status.success() => Err(error),
            Some(Err(error)) => Err(format!("cannot wait for git: {error}")),
            Some(Ok(_)) => Ok(()),
            None => Err("the reading was stopped".into()),
        }
    }
}

impl History for Log {
    fn next(&mut self, count: usize) -> Result<Page, String> {
        let mut commits = Vec::new();
        while commits.len() < count {
            let Some(fields) = self.fields()? else { break };
            commits.extend(commit_of(fields));
        }
        let has_more = self.has_more();
        if !has_more && self.errors.is_some() {
            self.finish()?;
        }
        Ok(Page { commits, has_more })
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        // Once ended, the one running is another's.
        if self.errors.is_some() {
            stop(&self.running);
        }
    }
}
