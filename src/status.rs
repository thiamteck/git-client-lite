use crate::git::{Git, GitError};
use crate::log::Change;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;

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

impl Kind {
    /// Tells if the file is in the last commit and on disk, so that it has changed blocks.
    pub fn has_both_sides(&self) -> bool {
        matches!(self, Kind::Modified | Kind::Renamed { .. })
    }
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

/// The commit at which a rebase stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct Rebase {
    pub step: usize,
    pub total: usize,
    pub subject: String,
    /// The rebase stopped because of a commit, and not at a step such as `edit`.
    pub can_skip: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The branch name, or the short hash for a detached HEAD. During a rebase, it is the name of the moving branch.
    pub head: String,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_commits: bool,
    pub operation: Operation,
    /// Set during a rebase that the app can finish.
    pub rebase: Option<Rebase>,
    /// The operation has several commits. Only a terminal can start it, and the app does not touch it.
    pub sequence: bool,
    pub staged: Vec<String>,
    /// These files have a staged version that is neither in the last commit nor on disk.
    pub partly_staged: Vec<String>,
    /// The files that belong to an open cherry-pick or revert.
    pub operation_files: HashSet<String>,
    /// Git hides other changes during a rebase, or during a merge with `merge.autoStash`, and restores them after it.
    pub stashed: bool,
    pub entries: Vec<Entry>,
}

pub fn load(git: &Git) -> Result<Status, GitError> {
    let out = git.run(&["status", "--porcelain=v2", "--branch", "--renames", "-z", "-uall"])?;
    let mut status = parse(&String::from_utf8_lossy(&out));
    status.operation = operation(git);
    status.sequence = git.git_path("sequencer").exists();
    if status.operation == Operation::Rebase {
        status.rebase = rebase(git);
        let name = fs::read_to_string(git.git_path("rebase-merge/head-name")).unwrap_or_default();
        if let Some(name) = name.trim().strip_prefix("refs/heads/") {
            status.head = name.into();
        }
    }
    let selected = match status.operation {
        Operation::CherryPick => Some("CHERRY_PICK_HEAD"),
        Operation::Revert => Some("REVERT_HEAD"),
        _ => None,
    };
    if let Some(commit) = selected {
        let options = ["-r", "--name-only", "--no-commit-id", "-z", "-m", "--first-parent", "--root"];
        let out = git.run(&[&["diff-tree"], &options[..], &[commit]].concat())?;
        let conflicts = status.entries.iter().filter(|entry| entry.kind == Kind::Conflicted);
        status.operation_files = conflicts.map(|entry| entry.path.clone()).chain(status.staged.clone()).collect();
        let out = String::from_utf8_lossy(&out);
        status.operation_files.extend(out.split('\0').filter(|path| !path.is_empty()).map(String::from));
    }
    status.stashed = ["MERGE_AUTOSTASH", "rebase-merge/autostash"].iter().any(|name| git.git_path(name).exists());
    for entry in &mut status.entries {
        entry.on_disk = entry.kind != Kind::Deleted || git.is_on_disk(&entry.path);
    }
    Ok(status)
}

/// The old type of a rebase has its files in another folder.
fn rebase(git: &Git) -> Option<Rebase> {
    let read = |name: &str| fs::read_to_string(git.git_path("rebase-merge").join(name)).ok();
    let number = |name: &str| read(name)?.trim().parse().ok();
    let message = read("message");
    // At `edit`, the commit is already on the branch.
    let can_skip = message.is_some() && read("amend").is_none();
    let message = message.unwrap_or_default();
    let subject = message.lines().next().unwrap_or_default().into();
    Some(Rebase { step: number("msgnum")?, total: number("end")?, subject, can_skip })
}

pub(crate) fn operation(git: &Git) -> Operation {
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
    let mut status = Status { has_commits: true, ..Status::default() };
    let mut hash = "";
    let mut records = out.split('\0').filter(|record| !record.is_empty());
    while let Some(record) = records.next() {
        let (tag, rest) = record.split_once(' ').unwrap_or((record, ""));
        // The path is the last field, and it can contain spaces.
        let path = |fields: usize| rest.splitn(fields, ' ').last().unwrap_or("").to_string();
        let code = rest.get(..2).unwrap_or("");
        if matches!(tag, "1" | "2") && !code.starts_with('.') {
            let path = path(if tag == "1" { 8 } else { 9 });
            if !code.ends_with('.') {
                status.partly_staged.push(path.clone());
            }
            status.staged.push(path);
        }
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
    pub fn has_conflicts(&self) -> bool {
        self.entries.iter().any(|entry| entry.kind == Kind::Conflicted)
    }

    /// Tells if something must end before another operation can start.
    pub fn is_open(&self) -> bool {
        self.operation != Operation::None || self.sequence || self.has_conflicts()
    }

    /// Fails if something must end before this command can start.
    pub fn check_not_open(&self, command: &str) -> Result<(), GitError> {
        if self.is_open() {
            return Err(GitError { command: command.into(), output: "Finish the open operation first.".into() });
        }
        Ok(())
    }

    /// Fails for files whose staged version this command would lose.
    pub fn check_not_partly_staged(&self, command: &str) -> Result<(), GitError> {
        if !self.partly_staged.is_empty() {
            let text = "These files are partly staged. Commit them, or unstage them in the other program:";
            let output = format!("{text}\n{}", self.partly_staged.join("\n"));
            return Err(GitError { command: command.into(), output });
        }
        Ok(())
    }

    /// Tells if the app can solve the conflicts, and finish the operation.
    pub fn can_solve(&self) -> bool {
        (self.operation != Operation::Rebase || self.rebase.is_some()) && !self.sequence
    }

    /// Returns the files that are new or have a new name. Git can know them without their content.
    pub fn new_files(&self) -> Vec<&str> {
        let new = self.entries.iter().filter(|entry| matches!(entry.kind, Kind::Added | Kind::Renamed { .. }));
        new.map(|entry| entry.path.as_str()).collect()
    }

    /// Returns the open files that a commit or a stash also changes. Windows ignores upper and lower case.
    pub fn open_in<'a>(&self, changes: impl Iterator<Item = &'a Change>) -> Vec<&str> {
        let paths: HashSet<String> =
            changes.flat_map(|change| [change.old_path.to_lowercase(), change.path.to_lowercase()]).collect();
        let touched = |path: &str| paths.contains(&path.to_lowercase());
        let open = self.entries.iter().filter(|entry| touched(&entry.path) || touched(entry.committed_path()));
        open.map(|entry| entry.path.as_str()).collect()
    }

    fn add(&mut self, path: String, kind: Kind) {
        self.entries.push(Entry { path, kind, on_disk: true });
    }
}

/// Fails if one of these paths is on the disk, but Git does not track it. `paths` has a zero byte after each path. Git
/// overwrites such a file without a warning if it is ignored, or with `git reset --hard`.
pub fn check_untracked(git: &Git, paths: &[u8]) -> Result<(), GitError> {
    // Windows ignores upper and lower case.
    let tracked = git.run(&["ls-files", "-z"])?;
    let tracked = String::from_utf8_lossy(&tracked).to_lowercase();
    let tracked: HashSet<&str> = tracked.split('\0').collect();
    let mut found = BTreeSet::new();
    for path in String::from_utf8_lossy(paths).split('\0').filter(|path| !path.is_empty()) {
        // A file can also be in the place of a folder.
        let folders = path.match_indices('/').map(|(i, _)| &path[..i]);
        let folders = folders.filter(|folder| !git.root().join(folder).is_dir());
        let is_untracked = |path: &&str| git.is_on_disk(path) && !tracked.contains(&*path.to_lowercase());
        let Some(path) = folders.chain([path]).find(is_untracked) else { continue };
        let is_folder = git.root().join(path).is_dir();
        if !is_folder || !git.run(&["ls-files", "--others", "-z", "--", path])?.is_empty() {
            found.insert(path.to_string());
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let text = "Git does not track these files. Move them first, because they get overwritten:";
    let output = format!("{text}\n{}", Vec::from_iter(found).join("\n"));
    Err(GitError { command: "git ls-files".into(), output })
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
