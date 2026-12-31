//! Moves the commits of the current branch onto another branch.

use crate::branches::CHANGED;
use crate::git::{Git, GitError};
use crate::status::{self, Kind, Rebase, Status};
use std::fs;
use std::path::Path;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    /// The next commit has conflicts, or the user asked for a stop here in a terminal.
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

/// Fails with the reason if a rebase cannot start now.
pub fn check_ready(git: &Git) -> Result<Status, GitError> {
    let status = status::load(git)?;
    if status.is_open() {
        return Err(error("Finish the open operation first."));
    }
    if !status.partly_staged.is_empty() {
        let text = "These files are partly staged. Commit them, or unstage them in the other program:";
        return Err(error(format!("{text}\n{}", status.partly_staged.join("\n"))));
    }
    // Git cannot put such a file away. It then stops in the middle, or it adds the file again.
    let on_disk = status.entries.iter().filter_map(|entry| match &entry.kind {
        Kind::Deleted if entry.on_disk => Some(entry.path.as_str()),
        Kind::Renamed { from } if from.to_lowercase() != entry.path.to_lowercase() && git.is_on_disk(from) => {
            Some(from)
        }
        _ => None,
    });
    let on_disk: Vec<_> = on_disk.collect();
    if !on_disk.is_empty() {
        let text = "Git does not track these files anymore, but they are still on the disk. Commit this change first:";
        return Err(error(format!("{text}\n{}", on_disk.join("\n"))));
    }
    Ok(status)
}

pub fn start(git: &Git, onto: &str) -> Result<Outcome, GitError> {
    start_with(git, onto, onto)
}

/// Fails if a rebase of the commits after `upstream` overwrites a file that Git does not track.
pub fn check_files(git: &Git, onto: &str, upstream: &str) -> Result<(), GitError> {
    // Git checks out `onto`, and then the files of each commit.
    let mut paths = git.run(&["diff", "--name-only", "--no-renames", "-z", "HEAD", onto, "--"])?;
    let range = format!("{upstream}..HEAD");
    paths.extend(git.run(&["log", "--format=", "--name-only", "--no-renames", "-z", &range, "--"])?);
    status::check_untracked(git, &paths)
}

/// Moves the commits after `upstream`. Git puts open changes away, and restores them after the last commit.
pub fn start_with(git: &Git, onto: &str, upstream: &str) -> Result<Outcome, GitError> {
    let status = check_ready(git)?;
    check_files(git, onto, upstream)?;
    // Git cannot stash a file that it knows without its content.
    if !status.new_files().is_empty() {
        git.run_paths(&["add", "--force"], &status.new_files())?;
    }
    run(git, &["--merge", "--autostash", "--onto", onto, upstream])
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
    remove_conflict_list(git)?;
    run(git, &["--continue"])
}

/// Git adds a list of the conflicts to the message, and expects that an editor removes it.
fn remove_conflict_list(git: &Git) -> Result<(), GitError> {
    for name in ["rebase-merge/message", "MERGE_MSG"] {
        let file = git.git_path(name);
        let Ok(text) = fs::read(&file) else { continue };
        let list = b"\n# Conflicts:\n#\t";
        // With `commit.cleanup=scissors`, Git puts this line before the list.
        let cut = b"\n# ------------------------ >8 ---";
        let find = |what: &[u8]| text.windows(what.len()).rposition(|part| part == what);
        if let Some(start) = find(cut).or_else(|| find(list)) {
            fs::write(&file, &text[..=start]).map_err(|e| error(e.to_string()))?;
        }
    }
    Ok(())
}

/// Leaves out the commit that the user saw, and goes on with the next one.
pub fn skip(git: &Git, seen: &Rebase) -> Result<Outcome, GitError> {
    if !seen.can_skip || status::load(git)?.rebase.as_ref() != Some(seen) {
        return Err(error(CHANGED));
    }
    run(git, &["--skip"])
}

/// Goes back to the state before the rebase.
pub fn abort(git: &Git) -> Result<Outcome, GitError> {
    run(git, &["--abort"])
}

fn run(git: &Git, args: &[&str]) -> Result<Outcome, GitError> {
    let newest = || git.text(&["rev-parse", "--verify", "--quiet", "refs/stash"]).ok();
    let state = || Ok::<_, GitError>((status::load(git)?, git.text(&["rev-parse", "HEAD"])?));
    let (stash, before) = (newest(), state()?);
    // The normal cleanup removes the lines of a message that start with `#`, and some empty lines. For `--continue`, Git
    // adds a help text to the message, and only `scissors` removes it again.
    let cleanup = if args == ["--continue"] { "commit.cleanup=scissors" } else { "commit.cleanup=verbatim" };
    // A colon means no editor.
    let quiet = git.with_env("GIT_EDITOR", Path::new(":"));
    let mut result = quiet.run(&[&["-c", cleanup, "rebase"], args].concat());
    let folder = git.git_path("rebase-merge");
    if let Err(error) = &mut result
        && folder.exists()
        && !folder.join("head-name").exists()
    {
        // Git could not put all changes away, such as for a locked file. Only this folder knows the changes that are
        // gone from the disk. This moves them to the stash list, and ends the rebase.
        git.run(&["rebase", "--quit"])?;
        if newest() != stash {
            error.output += "\n\nThe rebase did not start. The Stash tab has your open changes.";
        }
    }
    let after = state()?;
    let is_new = (&after.0.rebase, &after.1) != (&before.0.rebase, &before.1);
    if after.0.rebase.is_some() && (result.is_ok() || after.0.has_conflicts() && is_new) {
        return Ok(Outcome::Stopped);
    }
    result?;
    // If the open changes do not fit, Git still reports success.
    Ok(if newest() == stash { Outcome::Done } else { Outcome::Stashed })
}
