//! Moves the commits of the current branch onto another branch.

use crate::git::{Git, GitError};
use crate::status;
use std::path::Path;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    /// The next commit has conflicts.
    Stopped,
    /// The rebase is complete, but some open changes did not fit. Git keeps them in a stash.
    Stashed,
}

/// What a rebase onto another branch does.
#[derive(Debug, PartialEq)]
pub struct Check {
    /// The number of commits that get a new hash.
    pub commits: usize,
    /// The number of these commits that a remote branch has.
    pub pushed: usize,
    /// The number of merge commits, which a rebase removes.
    pub merges: usize,
    /// The current branch already has all commits of the other one.
    pub up_to_date: bool,
}

fn error(output: impl Into<String>) -> GitError {
    GitError { command: "git rebase".into(), output: output.into() }
}

pub fn check(git: &Git, onto: &str) -> Result<Check, GitError> {
    let range = format!("{onto}..HEAD");
    let count = |options: &[&str]| -> Result<usize, GitError> {
        Ok(git.text(&[&["rev-list", "--count", &range], options].concat())?.parse().unwrap_or(0))
    };
    let commits = count(&[])?;
    Ok(Check {
        commits,
        pushed: commits - count(&["--not", "--remotes"])?,
        merges: count(&["--merges"])?,
        up_to_date: git.run(&["merge-base", "--is-ancestor", onto, "HEAD"]).is_ok(),
    })
}

/// Git puts open changes away, and restores them after the last commit.
pub fn start(git: &Git, onto: &str) -> Result<Outcome, GitError> {
    let status = status::load(git)?;
    if status.is_open() {
        return Err(error("Finish the open operation first."));
    }
    if !status.partly_staged.is_empty() {
        let text = "These files are partly staged. Commit them, or unstage them in the other program:";
        return Err(error(format!("{text}\n{}", status.partly_staged.join("\n"))));
    }
    // Git cannot stash a file that it knows without its content.
    if !status.new_files().is_empty() {
        git.run_paths(&["add", "--force"], &status.new_files())?;
    }
    run(git, &["--merge", "--autostash", onto])
}

/// Commits the solved files, and goes on with the next commit.
pub fn resume(git: &Git) -> Result<Outcome, GitError> {
    if status::load(git)?.has_conflicts() {
        return Err(error("Solve all conflicts first."));
    }
    // Git refuses to go on with a change that is not staged. It ignores submodules, so they do not get into the commit.
    let changed = git.run(&["diff", "--name-only", "-z", "--ignore-submodules=all"])?;
    let changed = String::from_utf8_lossy(&changed);
    let changed: Vec<_> = changed.split('\0').filter(|path| !path.is_empty()).collect();
    if !changed.is_empty() {
        git.run_paths(&["add", "--all", "--force"], &changed)?;
    }
    run(git, &["--continue"])
}

/// Leaves out the current commit, and goes on with the next one.
pub fn skip(git: &Git) -> Result<Outcome, GitError> {
    run(git, &["--skip"])
}

/// Goes back to the state before the rebase.
pub fn abort(git: &Git) -> Result<Outcome, GitError> {
    run(git, &["--abort"])
}

fn run(git: &Git, args: &[&str]) -> Result<Outcome, GitError> {
    let newest = || git.text(&["rev-parse", "--verify", "--quiet", "refs/stash"]).ok();
    let before = newest();
    // Git skips the editor for the commit message if its name is a colon.
    let result = git.with_env("GIT_EDITOR", Path::new(":")).run(&[&["rebase"], args].concat());
    let status = status::load(git)?;
    if status.rebase.is_some() && status.has_conflicts() {
        return Ok(Outcome::Stopped);
    }
    result?;
    // If the open changes do not fit, Git still reports success.
    Ok(if newest() == before { Outcome::Done } else { Outcome::Stashed })
}
