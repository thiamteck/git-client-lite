//! Lists, creates, applies, and drops stashes.

use crate::files;
use crate::git::{Git, GitError};
use crate::log::{self, Change, DATE};
use crate::status;
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Stash {
    pub hash: String,
    pub message: String,
    pub date: String,
}

/// A changed file, and the two commits that have its versions. A new file has no parent.
#[derive(Clone, Debug)]
pub struct File {
    pub commit: String,
    pub parent: Option<String>,
    pub change: Change,
}

fn error(output: impl Into<String>) -> GitError {
    GitError { command: "git stash".into(), output: output.into() }
}

/// Returns the stashes. The newest is first, and its position is 0.
pub fn list(git: &Git) -> Result<Vec<Stash>, GitError> {
    let text = git.text(&["stash", "list", "-z", DATE, "--format=%H%x1f%cd%x1f%gs"])?;
    let stash = |record: &str| {
        let mut fields = record.splitn(3, '\x1f');
        let (hash, date, message) = (fields.next()?, fields.next()?, fields.next()?);
        // Git writes `On main: my work`. A branch name cannot contain a colon.
        let own = message.strip_prefix("On ").and_then(|text| text.split_once(": "));
        let message = own.map_or(message, |(_, message)| message);
        Some(Stash { hash: hash.into(), message: message.into(), date: date.into() })
    };
    Ok(text.split('\0').filter_map(stash).collect())
}

pub fn files(git: &Git, hash: &str) -> Result<Vec<File>, GitError> {
    let parent = format!("{hash}^1");
    let changes = log::changes(git, Some(&parent), hash)?.into_iter();
    let mut files: Vec<_> =
        changes.map(|change| File { commit: hash.into(), parent: Some(parent.clone()), change }).collect();
    files.extend(new_files(git, hash)?);
    Ok(files)
}

/// Returns the unversioned files of a stash. Git keeps them in a commit of their own.
fn new_files(git: &Git, hash: &str) -> Result<Vec<File>, GitError> {
    let Ok(commit) = git.text(&["rev-parse", "--verify", "--quiet", &format!("{hash}^3")]) else { return Ok(vec![]) };
    let changes = log::changes(git, None, &commit)?.into_iter();
    Ok(changes.map(|change| File { commit: commit.clone(), parent: None, change }).collect())
}

/// Stashes all open changes. Returns false if there was nothing to stash.
pub fn push(git: &Git, message: &str, unversioned: bool) -> Result<bool, GitError> {
    let newest = || git.text(&["rev-parse", "--verify", "--quiet", "refs/stash"]).ok();
    let mut args = vec!["stash", "push", "--quiet"];
    if unversioned {
        args.push("--include-untracked");
    }
    if !message.is_empty() {
        args.extend(["-m", message]);
    }
    // Git cannot stash a file that it knows without its content.
    let status = status::load(git)?;
    if !status.new_files().is_empty() {
        git.run_paths(&["add", "--force"], &status.new_files())?;
    }
    let before = newest();
    // With literal paths, Git 2.53 stashes the new files, but it also leaves them on disk.
    git.with_env("GIT_LITERAL_PATHSPECS", Path::new("0")).run(&args)?;
    Ok(newest() != before)
}

/// Applies a stash, and keeps it in the list. Returns true if there are conflicts.
pub fn apply(git: &Git, hash: &str) -> Result<bool, GitError> {
    let status = status::load(git)?;
    if status.is_open() {
        return Err(error("Finish the open operation first."));
    }
    // Git merges a stash into staged changes. Then a conflict can overwrite the only copy of open work.
    let files = files(git, hash)?;
    let (tracked, new): (Vec<_>, Vec<_>) = files.iter().partition(|file| file.parent.is_some());
    // Git also applies a change to a file that got a new name after the stash.
    let in_stash = |path: &str| tracked.iter().any(|file| file.change.path == path || file.change.old_path == path);
    let mut renames = log::changes(git, Some(&format!("{hash}^1")), "HEAD")?;
    renames.retain(|change| change.status == 'R' && in_stash(&change.old_path));
    let open = status.open_in(tracked.iter().map(|file| &file.change).chain(&renames));
    if !open.is_empty() {
        return Err(error(format!("These files have open changes:\n{}", open.join("\n"))));
    }
    // Git restores a part of the stash before it finds these files.
    let new: Vec<_> = new.into_iter().map(|file| file.change.path.as_str()).collect();
    // After `git rm --cached`, both parts of the stash have the file.
    let (twice, only_new): (Vec<_>, Vec<_>) = new.iter().copied().partition(|path| in_stash(path));
    let mut existing: Vec<_> = only_new.into_iter().filter(|path| git.is_on_disk(path)).collect();
    // Git replaces a file without a question if it ignores the file. No list of files has such a file.
    let added = tracked.iter().map(|file| &file.change).filter(|change| matches!(change.status, 'A' | 'R'));
    let added: Vec<_> = added.map(|change| change.path.as_str()).filter(|path| git.is_on_disk(path)).collect();
    if !added.is_empty() {
        let known: HashSet<String> = files::list(git)?.iter().map(|path| path.to_lowercase()).collect();
        existing.extend(added.into_iter().filter(|path| !known.contains(&path.to_lowercase())));
    }
    if !existing.is_empty() {
        return Err(error(format!("These files already exist:\n{}", existing.join("\n"))));
    }
    let mut target = hash.to_string();
    if !twice.is_empty() {
        // Git reports an error for such a file, so apply only the tracked part.
        let (tree, base, index) = (format!("{hash}^{{tree}}"), format!("{hash}^1"), format!("{hash}^2"));
        target = git.text(&["commit-tree", "-p", &base, "-p", &index, "-m", "stash", &tree])?;
    }
    let result = git.run(&["stash", "apply", "--quiet", &target]);
    let conflicts = result.is_err() && status::load(git)?.has_conflicts();
    if !conflicts {
        result?;
    }
    // With conflicts, an older Git leaves out the new files.
    let missing: Vec<_> = new.into_iter().filter(|path| !git.is_on_disk(path)).collect();
    if !missing.is_empty() {
        git.run_paths(&["restore", &format!("--source={hash}^3"), "--worktree"], &missing)?;
    }
    Ok(conflicts)
}

/// Deletes a stash. Another program can change the positions, so this looks for the hash.
pub fn drop(git: &Git, hash: &str) -> Result<(), GitError> {
    let position = list(git)?.iter().position(|stash| stash.hash == hash);
    let position = position.ok_or_else(|| error("This stash does not exist anymore."))?;
    git.run(&["stash", "drop", "--quiet", &format!("stash@{{{position}}}")])?;
    Ok(())
}
