//! Takes a commit from another branch, or takes a commit back.

use crate::git::{Git, GitError};
use crate::log;
use crate::status::{self, Operation};
use std::fs;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    /// Conflicts, or a solution that Git knew already. The user must commit it.
    Conflicts,
    /// The current branch already has the result.
    Nothing,
}

/// Goes back to the state before the operation. Other open changes stay.
pub fn abort(git: &Git, operation: Operation) -> Result<(), GitError> {
    let command = match operation {
        Operation::Merge => "merge",
        Operation::CherryPick => "cherry-pick",
        Operation::Revert => "revert",
        Operation::None | Operation::Rebase => unreachable!("The app offers no abort here"),
    };
    git.run(&[command, "--abort"]).map(drop)
}

pub fn cherry_pick(git: &Git, hash: &str) -> Result<Outcome, GitError> {
    apply(git, &["cherry-pick"], hash)
}

/// Creates a commit that takes back the changes of another commit.
pub fn revert(git: &Git, hash: &str) -> Result<Outcome, GitError> {
    apply(git, &["revert", "--no-edit"], hash)
}

fn error(command: &str, output: impl Into<String>) -> GitError {
    GitError { command: format!("git {command}"), output: output.into() }
}

fn apply(git: &Git, command: &[&str], hash: &str) -> Result<Outcome, GitError> {
    let status = status::load(git)?;
    if status.is_open() {
        return Err(error(command[0], "Finish the open operation first."));
    }
    if !status.partly_staged.is_empty() {
        let text = "These files are partly staged. Commit them, or unstage them in the other program:";
        return Err(error(command[0], format!("{text}\n{}", status.partly_staged.join("\n"))));
    }
    // Git can start with an open change in such a file. The change then gets lost, or goes into the new commit.
    let parent = git.text(&["rev-parse", "--verify", "--quiet", &format!("{hash}^")]).ok();
    let open = log::changes(git, parent.as_deref(), hash)?;
    let open = status.open_in(open.iter());
    if !open.is_empty() {
        return Err(error(command[0], format!("These files have open changes:\n{}", open.join("\n"))));
    }
    // Git refuses to start with staged changes, also if a file is only marked as new.
    let new = status.new_files();
    if !status.staged.is_empty() || !new.is_empty() {
        git.run(&["reset", "--quiet"])?;
    }
    let result = run(git, &[command, &[hash]].concat());
    let is_open = status::load(git).map_or(true, |status| status.is_open());
    if !new.is_empty() && !is_open {
        git.run_paths(&["add", "--intent-to-add", "--force"], &new)?;
    }
    result
}

fn run(git: &Git, command: &[&str]) -> Result<Outcome, GitError> {
    let before = git.text(&["rev-parse", "HEAD"])?;
    // The exit code is 1 for conflicts and for no effect. A refused command has another code.
    let out = git.run_output(command, 0..=1)?;
    let status = status::load(git)?;
    if git.text(&["rev-parse", "HEAD"])? != before {
        return Ok(Outcome::Done);
    }
    if status.has_conflicts() {
        return Ok(Outcome::Conflicts);
    }
    if !status.staged.is_empty() {
        // Git knew the solution of a conflict, or a hook stopped the commit. Since version 2.56, both have the exit
        // code 1. Only after a conflict does the message have a list of the files.
        let message = fs::read_to_string(git.git_path("MERGE_MSG")).unwrap_or_default();
        if message.contains(" Conflicts:\n") {
            return Ok(Outcome::Conflicts);
        }
        return Err(error(command[0], String::from_utf8_lossy(&out.stderr).trim()));
    }
    if status.operation != Operation::None {
        abort(git, status.operation)?;
    }
    Ok(Outcome::Nothing)
}

/// Removes the last commit, and keeps its changes as open changes. Returns its message.
pub fn undo(git: &Git, hash: &str) -> Result<String, GitError> {
    if git.text(&["rev-parse", "HEAD"])? != hash {
        return Err(error("reset", "This is not the last commit anymore."));
    }
    if !git.text(&["for-each-ref", "--contains", hash, "refs/remotes"])?.is_empty() {
        return Err(error("reset", "A remote branch already contains this commit. Use Revert Commit."));
    }
    let message = git.text(&["log", "-1", "--format=%B", hash])?;
    git.run(&["reset", "--quiet", "--soft", &format!("{hash}^")])?;
    Ok(message)
}
