//! What `git` says of a repository: the changes of its working tree, or
//! those of one commit.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Untracked files bigger than this are listed without their lines.
const MAX_UNTRACKED: u64 = 512 * 1024;

/// How every diff is written, for `udiff` to read.
const DIFF_FORMAT: &[&str] =
    &["--no-color", "--no-ext-diff", "--no-textconv", "-M", "--src-prefix=a/", "--dst-prefix=b/"];

fn git(root: &Path, arguments: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=off"])
        .args(arguments)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr);
        return Err(error.lines().next().unwrap_or("git failed").to_string());
    }
    Ok(out.stdout)
}

/// The top of the repository `dir` is in.
pub fn repo_root(folder: &Path) -> Result<PathBuf, String> {
    let out = git(folder, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(String::from_utf8_lossy(&out).trim_end()))
}

/// An untracked file as a unified diff that adds it.
fn untracked_diff(root: &Path, path: &str) -> String {
    let mut out = format!("diff --git a/{path} b/{path}\nnew file mode 100644\n");
    let full = root.join(path);
    let big = std::fs::metadata(&full).map_or(true, |metadata| metadata.len() > MAX_UNTRACKED);
    let bytes = if big { None } else { std::fs::read(&full).ok() };
    match bytes {
        Some(bytes) if !bytes[..bytes.len().min(8000)].contains(&0) => {
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            if !lines.is_empty() {
                out += &format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n", lines.len());
                for line in lines {
                    out += &format!("+{line}\n");
                }
            }
        }
        _ => out += &format!("Binary files /dev/null and b/{path} differ\n"),
    }
    out
}

/// The working tree against `HEAD` (against nothing before the first
/// commit), with untracked files as new ones.
pub fn working_diff(root: &Path) -> Result<String, String> {
    let base = if git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok() {
        "HEAD"
    } else {
        // The empty tree.
        "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
    };
    let mut arguments = vec!["diff", base];
    arguments.extend(DIFF_FORMAT);
    let diff = git(root, &arguments)?;
    let mut text = String::from_utf8_lossy(&diff).into_owned();
    let others = git(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in String::from_utf8_lossy(&others).split('\0').filter(|candidate| !candidate.is_empty()) {
        text += &untracked_diff(root, path);
    }
    Ok(text)
}

/// The whole identifier of a commit and its subject.
pub fn commit_named(root: &Path, name: &str) -> Result<(String, String), String> {
    let id = git(root, &["rev-parse", "--verify", "--end-of-options", &format!("{name}^{{commit}}")])?;
    let id = String::from_utf8_lossy(&id).trim_end().to_string();
    let subject = git(root, &["log", "-1", "--no-show-signature", "--no-patch", "--format=%s", &id])?;
    Ok((id, String::from_utf8_lossy(&subject).trim_end().to_string()))
}

/// The changes of a commit, by its whole identifier, against its first
/// parent, or against nothing if it has none.
pub fn commit_diff(root: &Path, id: &str) -> Result<String, String> {
    let line = git(root, &["rev-list", "--parents", "-n", "1", id])?;
    let line = String::from_utf8_lossy(&line).into_owned();
    let mut arguments = vec!["diff-tree", "-p", "-r", "--no-commit-id"];
    arguments.extend(DIFF_FORMAT);
    match line.split_whitespace().nth(1) {
        Some(parent) => arguments.extend([parent, id]),
        None => arguments.extend(["--root", id]),
    }
    Ok(String::from_utf8_lossy(&git(root, &arguments)?).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Repository(PathBuf);

    impl Drop for Repository {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Repository {
        fn git(&self, arguments: &[&str]) {
            let identity = ["-c", "user.name=Someone", "-c", "user.email=someone@example.com"];
            let all: Vec<&str> =
                identity.iter().chain(&["-c", "commit.gpgsign=false"]).chain(arguments).copied().collect();
            git(&self.0, &all).unwrap();
        }

        fn commit(&self, file: &str) {
            std::fs::write(self.0.join(file), format!("text of {file}\n")).unwrap();
            self.git(&["add", "."]);
            self.git(&["commit", "-q", "-m", file]);
        }
    }

    #[test]
    fn a_commit_against_its_first_parent() {
        let folder = std::env::temp_dir().join(format!("telier-diff-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let repository = Repository(folder);
        repository.git(&["init", "-q", "-b", "main"]);
        repository.commit("one");
        repository.git(&["checkout", "-q", "-b", "side"]);
        repository.commit("two");
        repository.git(&["checkout", "-q", "main"]);
        repository.commit("three");
        repository.git(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
        let files = |name: &str| {
            let (id, _) = commit_named(&repository.0, name).unwrap();
            let files = crate::udiff::parse(&commit_diff(&repository.0, &id).unwrap());
            files.into_iter().map(|file| file.path).collect::<Vec<_>>()
        };
        assert_eq!(files("HEAD"), ["two"]);
        assert_eq!(files("HEAD^"), ["three"]);
        assert_eq!(files("HEAD^^"), ["one"]);
        assert_eq!(commit_named(&repository.0, "HEAD").unwrap().1, "merge");
        assert!(commit_named(&repository.0, "--all").is_err() && commit_named(&repository.0, "gone").is_err());
    }
}
