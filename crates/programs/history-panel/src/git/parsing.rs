//! What `git` writes, as the model.

use history_core::model::{Commit, CommitId, Reference, ReferenceKind, Signature};

/// Those of each commit in the log.
pub const FIELDS: usize = 7;

pub fn commit_of(fields: Vec<String>) -> Option<Commit> {
    let [id, parents, author, author_date, committer, committer_date, subject]: [String; FIELDS] =
        fields.try_into().ok()?;
    Some(Commit {
        id: CommitId::new(&id),
        parents: parents.split(' ').filter(|parent| !parent.is_empty()).map(CommitId::new).collect(),
        author: Signature { name: author, date: author_date },
        committer: Signature { name: committer, date: committer_date },
        subject,
    })
}

/// `branch` is the one checked out. Those that only point to another
/// reference, and those that are not of a commit, are left out.
pub fn reference_of(line: &str, branch: Option<&str>) -> Option<Reference> {
    let fields: Vec<&str> = line.split('\0').collect();
    let [name, kind, id, pointed_kind, pointed, upstream, symbolic] = fields.as_slice() else { return None };
    let target = match (*kind, *pointed_kind) {
        ("commit", _) => id,
        ("tag", "commit") => pointed,
        _ => return None,
    };
    let prefixes = [
        ("refs/heads/", ReferenceKind::Branch),
        ("refs/remotes/", ReferenceKind::Remote),
        ("refs/tags/", ReferenceKind::Tag),
    ];
    let (label, kind) = prefixes.iter().find_map(|(prefix, kind)| Some((name.strip_prefix(prefix)?, *kind)))?;
    symbolic.is_empty().then(|| Reference {
        name: name.to_string(),
        label: label.to_string(),
        kind,
        target: CommitId::new(target),
        upstream: (!upstream.is_empty()).then(|| upstream.to_string()),
        is_current: branch == Some(*name),
    })
}
