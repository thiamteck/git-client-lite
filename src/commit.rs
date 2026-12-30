use crate::git::{Git, GitError};
use crate::status::{Entry, Kind};
use std::collections::HashSet;
use std::fs;

/// Commits the content on disk of `entries`. All other staged files stay staged.
pub fn commit(git: &Git, entries: &[Entry], message: &str, amend: bool) -> Result<(), GitError> {
    // `git commit --only` adds a removed path again if it finds it on disk. This can be an ignored file,
    // a new file at the old path of a rename, or a rename that changes only upper or lower case.
    let special = entries.iter().any(|entry| match &entry.kind {
        Kind::Renamed { from } => git.is_on_disk(from),
        Kind::Deleted => git.is_on_disk(&entry.path),
        _ => false,
    });
    if special {
        return commit_with_temporary_index(git, entries, message, amend);
    }

    let mut args = vec!["commit", "--quiet", "--only", "-m", message];
    if amend {
        args.push("--amend");
    }
    if entries.is_empty() {
        return git.run(&args).map(drop);
    }
    let new: Vec<&str> = paths(entries, |entry| entry.kind == Kind::Unversioned);
    if !new.is_empty() {
        git.run_paths(&["add", "--intent-to-add"], &new)?;
    }
    let mut all = paths(entries, |_| true);
    all.extend(old_paths(entries));
    let result = git.run_paths(&args, &all);
    if result.is_err() && !new.is_empty() {
        git.run_paths(&["reset", "--quiet"], &new)?;
    }
    result.map(drop)
}

/// Commits through a copy of the index, so that a failure does not change the real one.
fn commit_with_temporary_index(git: &Git, entries: &[Entry], message: &str, amend: bool) -> Result<(), GitError> {
    let copy = git.git_path("lite-index");
    let io_error = |e: std::io::Error| GitError { command: "copy the index".into(), output: e.to_string() };
    fs::copy(git.git_path("index"), &copy).map_err(io_error)?;
    let temporary = git.with_env("GIT_INDEX_FILE", &copy);

    let add = paths(entries, |entry| entry.kind != Kind::Deleted);
    let mut remove = paths(entries, |entry| entry.kind == Kind::Deleted);
    remove.extend(old_paths(entries));
    remove.retain(|path| !add.contains(path));

    let mut args = vec!["commit", "--quiet", "-m", message];
    if amend {
        args.push("--amend");
    }
    let result = (|| {
        temporary.run(&["reset", "--quiet"])?;
        if !remove.is_empty() {
            temporary.run_paths(&["rm", "--quiet", "--cached", "--ignore-unmatch"], &remove)?;
        }
        if !add.is_empty() {
            // The user checked these files on purpose, so ignore rules do not matter.
            temporary.run_paths(&["add", "--force"], &add)?;
        }
        temporary.run(&args)
    })();
    let _ = fs::remove_file(&copy);
    result?;
    git.run_paths(&["reset", "--quiet"], &[add, remove].concat()).map(drop)
}

fn paths(entries: &[Entry], filter: impl Fn(&Entry) -> bool) -> Vec<&str> {
    entries.iter().filter(|entry| filter(entry)).map(|entry| entry.path.as_str()).collect()
}

fn old_paths(entries: &[Entry]) -> impl Iterator<Item = &str> {
    entries.iter().filter_map(|entry| match &entry.kind {
        Kind::Renamed { from } => Some(from.as_str()),
        _ => None,
    })
}

/// Commits a merge without open conflicts. Git allows only a commit of all changes here.
pub fn commit_merge(git: &Git, message: &str) -> Result<(), GitError> {
    // If this fails, `--all` stages nothing. An abort of the merge discards staged changes.
    git.run(&["commit", "--quiet", "--all", "-m", message]).map(drop)
}

/// Commits a cherry-pick or a revert without open conflicts. Git allows no choice of files here, but it commits
/// only staged files. So this stages the files again, and leaves all other changes.
pub fn commit_operation(git: &Git, paths: &[&str], message: &str) -> Result<(), GitError> {
    // Git does not find a file again whose deletion is already staged.
    let deleted = git.run(&["diff", "--cached", "--name-only", "--no-renames", "--diff-filter=D", "-z"])?;
    let deleted = String::from_utf8_lossy(&deleted);
    let deleted: HashSet<&str> = deleted.split('\0').collect();
    let paths: Vec<_> = paths.iter().copied().filter(|path| !deleted.contains(path)).collect();
    // Without a path, `add --all` stages everything.
    if !paths.is_empty() {
        git.run_paths(&["add", "--all", "--force"], &paths)?;
    }
    git.run(&["commit", "--quiet", "-m", message]).map(drop)
}

/// Returns the message that Git prepared for the operation, without its comments.
pub fn merge_message(git: &Git) -> String {
    let text = fs::read_to_string(git.git_path("MERGE_MSG")).unwrap_or_default();
    // Only the end is a comment. A line such as `#42: fix` belongs to the message.
    let text = text.split("\n# ------------------------ >8 ---").next().unwrap_or_default();
    let end = text.rfind("\n# Conflicts:\n#\t").unwrap_or(text.len());
    text[..end].trim().to_string()
}

pub fn last_message(git: &Git) -> String {
    git.text(&["log", "-1", "--format=%B"]).unwrap_or_default()
}

/// Tells if the last commit is already on the upstream branch.
pub fn head_is_pushed(git: &Git) -> bool {
    git.run(&["merge-base", "--is-ancestor", "HEAD", "@{upstream}"]).is_ok()
}

/// Goes back to the committed content. A new file becomes unversioned and stays on disk.
pub fn revert(git: &Git, entry: &Entry) -> Result<(), GitError> {
    let restore = ["restore", "--source=HEAD", "--staged", "--worktree"];
    match &entry.kind {
        Kind::Added => git.run_paths(&["reset", "--quiet"], &[&entry.path]),
        // The old path of a case-only rename is the file itself.
        Kind::Renamed { from } if from.to_lowercase() != entry.path.to_lowercase() && git.is_on_disk(from) => {
            let output = format!("{from} exists again. A revert of the rename would overwrite it.");
            Err(GitError { command: "git restore".into(), output })
        }
        Kind::Renamed { from } => {
            git.run_paths(&["reset", "--quiet"], &[from, &entry.path])?;
            git.run_paths(&restore, &[from])
        }
        _ => git.run_paths(&restore, &[&entry.path]),
    }
    .map(drop)
}

pub fn mark_resolved(git: &Git, path: &str) -> Result<(), GitError> {
    git.run_paths(&["add", "--all"], &[path]).map(drop)
}

/// Finds markers with 7 or more characters, because Git writes longer ones for some conflicts.
pub fn has_conflict_markers(content: &[u8]) -> bool {
    let is_marker = |line: &[u8], mark: u8| {
        let size = line.iter().take_while(|byte| **byte == mark).count();
        size >= 7 && line.get(size) == Some(&b' ')
    };
    content.split(|byte| *byte == b'\n').any(|line| is_marker(line, b'<') || is_marker(line, b'>'))
}
