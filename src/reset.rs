//! Moves the current branch to another commit.

use crate::branches::{self, check_place};
use crate::git::{Git, GitError};
use crate::status;
use std::collections::HashSet;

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
        git.run(&["reset", "--quiet", "--mixed", "--intent-to-add", &check.hash])?;
        return forget_extra_files(git);
    }
    // These are the files of the commit that Git does not track now.
    let args = ["diff", "--cached", "--name-only", "--no-renames", "--diff-filter=D", "-z", &check.hash];
    status::check_untracked(git, &git.run(&args)?)?;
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

/// After a mixed reset, the new files also have the files that are not on the disk, and the old name of a file that has
/// the same name in other letters.
fn forget_extra_files(git: &Git) -> Result<(), GitError> {
    let new = git.run(&[
        "diff",
        "--cached",
        "--name-only",
        "--ita-visible-in-index",
        "--diff-filter=A",
        "--no-renames",
        "-z",
    ])?;
    let new = String::from_utf8_lossy(&new);
    let old = git.run(&["ls-tree", "-r", "--name-only", "-z", "HEAD"])?;
    let old = String::from_utf8_lossy(&old).to_lowercase();
    let old: HashSet<&str> = old.split('\0').collect();
    let extra = new.split('\0').filter(|path| !path.is_empty());
    let extra: Vec<&str> = extra.filter(|path| !git.is_on_disk(path) || old.contains(&*path.to_lowercase())).collect();
    if !extra.is_empty() {
        git.run_input(&["update-index", "--force-remove", "-z", "--stdin"], extra.join("\0").into_bytes())?;
    }
    Ok(())
}
