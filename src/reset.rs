//! Moves the current branch to another commit.

use crate::branches::{self, check_place};
use crate::git::{Git, GitError};
use crate::status;
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// The changes of the removed commits become open changes.
    Mixed,
    /// The changes of the removed commits are gone, and the open changes stay.
    Keep,
    /// All changes are gone.
    Hard,
}

/// What a reset does to the commits.
#[derive(Clone, Debug)]
pub struct Check {
    /// The branch and its last commit, as the user saw them.
    place: (String, String),
    hash: String,
    /// The number of commits that leave the branch.
    pub leaving: usize,
    /// The number of these commits that no other branch or tag has.
    pub lost: usize,
    /// The commit is on the current branch.
    pub inside: bool,
}

fn error(output: impl Into<String>) -> GitError {
    GitError { command: "git reset".into(), output: output.into() }
}

pub fn check(git: &Git, hash: &str) -> Result<Check, GitError> {
    if status::load(git)?.is_open() {
        return Err(error("Finish the open operation first."));
    }
    let place = branches::place(git)?;
    let leaving = git.text(&["rev-list", "--count", &format!("{hash}..HEAD")])?;
    // On Windows, the branch can have other upper or lower case letters than `HEAD`.
    let head = git.text(&["symbolic-ref", "--quiet", "HEAD"]).unwrap_or_default();
    let head = match head.is_empty() {
        true => head,
        false => git.text(&["for-each-ref", "--ignore-case", "--count=1", "--format=%(refname:lstrip=2)", &head])?,
    };
    let exclude = format!("--exclude={head}");
    let others = ["--not", hash, &exclude, "--branches", "--tags", "--remotes"];
    let lost = git.text(&[&["rev-list", "--count", "HEAD"], &others[..]].concat())?;
    Ok(Check {
        place,
        hash: hash.into(),
        leaving: leaving.parse().unwrap_or(0),
        lost: lost.parse().unwrap_or(0),
        inside: git.run(&["merge-base", "--is-ancestor", hash, "HEAD"]).is_ok(),
    })
}

pub fn run(git: &Git, check: &Check, mode: Mode) -> Result<(), GitError> {
    check_place(git, &check.place)?;
    let status = status::load(git)?;
    if status.is_open() {
        return Err(error("Finish the open operation first."));
    }
    if mode != Mode::Hard && !status.partly_staged.is_empty() {
        let text = "These files are partly staged. Commit them, or unstage them in the other program:";
        return Err(error(format!("{text}\n{}", status.partly_staged.join("\n"))));
    }
    if mode == Mode::Mixed {
        // The files that are new in the removed commits stay known to Git.
        return git.run(&["reset", "--quiet", "--mixed", "--intent-to-add", &check.hash]).map(drop);
    }
    let blocked = untracked_in_the_way(git, &check.hash)?;
    if !blocked.is_empty() {
        let text = "Git does not track these files, and the reset would overwrite them. Move them first:";
        return Err(error(format!("{text}\n{}", blocked.join("\n"))));
    }
    if mode == Mode::Hard {
        return git.run(&["reset", "--quiet", "--hard", &check.hash]).map(drop);
    }
    git.run(&["reset", "--quiet", "--keep", &check.hash])?;
    // Git forgets the new files of the open changes, but keeps them on the disk.
    let tracked = git.run(&["ls-files", "-z"])?;
    let tracked = String::from_utf8_lossy(&tracked);
    let tracked: HashSet<&str> = tracked.split('\0').collect();
    let mut new = status.new_files();
    new.retain(|path| !tracked.contains(path) && git.is_on_disk(path));
    if !new.is_empty() {
        git.run_paths(&["add", "--intent-to-add", "--force"], &new)?;
    }
    Ok(())
}

/// Finds files that the commit has, that Git does not track now, and that are on the disk. `git reset --hard` overwrites
/// them without a warning.
fn untracked_in_the_way(git: &Git, hash: &str) -> Result<Vec<String>, GitError> {
    let args = ["diff", "--cached", "--name-only", "--no-renames", "--diff-filter=D", "-z", hash];
    let missing = git.run(&args)?;
    let tracked = git.run(&["ls-files", "-z"])?;
    let (missing, tracked) = (String::from_utf8_lossy(&missing), String::from_utf8_lossy(&tracked));
    let tracked: HashSet<&str> = tracked.split('\0').collect();
    let mut found = BTreeSet::new();
    for path in missing.split('\0').filter(|path| !path.is_empty()) {
        // A file can also be in the place of a folder that the commit needs.
        let folders =
            path.match_indices('/').map(|(i, _)| &path[..i]).filter(|folder| !git.root().join(folder).is_dir());
        let in_the_way = folders.chain([path]).find(|path| git.is_on_disk(path) && !tracked.contains(path));
        found.extend(in_the_way.map(String::from));
    }
    Ok(found.into_iter().collect())
}
