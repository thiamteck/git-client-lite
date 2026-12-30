use crate::git::{Git, GitError};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Modified,
    Added,
    Deleted,
    Renamed { from: String },
    Conflicted,
    Unversioned,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
    pub on_disk: bool,
}

impl Entry {
    /// Returns the path in the last commit.
    pub fn committed_path(&self) -> &str {
        match &self.kind {
            Kind::Renamed { from } => from,
            _ => &self.path,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Operation {
    #[default]
    None,
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The branch name, or the short hash for a detached HEAD.
    pub head: String,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_commits: bool,
    pub operation: Operation,
    /// With `merge.autoStash`, Git hides other changes during a merge, and restores them after it.
    pub stashed: bool,
    pub entries: Vec<Entry>,
}

pub fn load(git: &Git) -> Result<Status, GitError> {
    let out = git.run(&["status", "--porcelain=v2", "--branch", "--renames", "-z", "-uall"])?;
    let mut status = parse(&String::from_utf8_lossy(&out));
    status.operation = operation(git);
    status.stashed = git.git_path("MERGE_AUTOSTASH").exists();
    for entry in &mut status.entries {
        entry.on_disk = entry.kind != Kind::Deleted || git.is_on_disk(&entry.path);
    }
    Ok(status)
}

fn operation(git: &Git) -> Operation {
    // A rebase stops with CHERRY_PICK_HEAD in some cases, so look for the rebase first.
    [
        ("rebase-merge", Operation::Rebase),
        ("rebase-apply", Operation::Rebase),
        ("MERGE_HEAD", Operation::Merge),
        ("CHERRY_PICK_HEAD", Operation::CherryPick),
        ("REVERT_HEAD", Operation::Revert),
    ]
    .into_iter()
    .find(|(name, _)| git.git_path(name).exists())
    .map_or(Operation::None, |(_, operation)| operation)
}

fn parse(out: &str) -> Status {
    let mut status = Status {
        head: String::new(),
        detached: false,
        upstream: None,
        ahead: 0,
        behind: 0,
        has_commits: true,
        operation: Operation::None,
        stashed: false,
        entries: vec![],
    };
    let mut hash = "";
    let mut records = out.split('\0').filter(|record| !record.is_empty());
    while let Some(record) = records.next() {
        let (tag, rest) = record.split_once(' ').unwrap_or((record, ""));
        // The path is the last field, and it can contain spaces.
        let path = |fields: usize| rest.splitn(fields, ' ').last().unwrap_or("").to_string();
        let code = rest.get(..2).unwrap_or("");
        match tag {
            "#" => match rest.split_once(' ').unwrap_or((rest, "")) {
                ("branch.oid", "(initial)") => status.has_commits = false,
                ("branch.oid", value) => hash = value,
                ("branch.head", "(detached)") => status.detached = true,
                ("branch.head", value) => status.head = value.to_string(),
                ("branch.upstream", value) => status.upstream = Some(value.to_string()),
                ("branch.ab", value) => {
                    let mut counts = value.split(' ').map(|n| n[1..].parse().unwrap_or(0));
                    status.ahead = counts.next().unwrap_or(0);
                    status.behind = counts.next().unwrap_or(0);
                }
                _ => {}
            },
            "1" => {
                let kind = match code {
                    "AD" => continue,
                    _ if code.contains('D') => Kind::Deleted,
                    _ if code.contains('A') => Kind::Added,
                    _ => Kind::Modified,
                };
                status.add(path(8), kind);
            }
            "2" => {
                let from = records.next().unwrap_or("").to_string();
                match code {
                    _ if code.ends_with('D') => status.add(from, Kind::Deleted),
                    _ if code.contains('C') => status.add(path(9), Kind::Added),
                    _ => status.add(path(9), Kind::Renamed { from }),
                }
            }
            "u" => status.add(path(10), Kind::Conflicted),
            "?" => status.add(rest.to_string(), Kind::Unversioned),
            _ => {}
        }
    }
    if status.detached {
        status.head = hash.get(..7).unwrap_or(hash).to_string();
    }
    status
}

impl Status {
    fn add(&mut self, path: String, kind: Kind) {
        self.entries.push(Entry { path, kind, on_disk: true });
    }
}

/// A path can be both deleted from the index and unversioned, so the two entries need different keys.
pub fn key(entry: &Entry) -> String {
    if entry.kind == Kind::Unversioned { format!("{}?", entry.path) } else { entry.path.clone() }
}

/// Returns the check state of each entry. A choice in `old` wins over the default.
pub fn checks(old: &HashMap<String, bool>, entries: &[Entry]) -> HashMap<String, bool> {
    let unversioned = entries.iter().any(|entry| entry.kind == Kind::Unversioned);
    let default = |entry: &Entry| match entry.kind {
        Kind::Unversioned => false,
        // This can be a rename outside Git. A commit of only the deletion would lose the file.
        Kind::Deleted if !entry.on_disk => !unversioned,
        _ => true,
    };
    entries
        .iter()
        .map(|entry| {
            let key = key(entry);
            let checked = old.get(&key).copied().unwrap_or_else(|| default(entry));
            (key, checked)
        })
        .collect()
}
