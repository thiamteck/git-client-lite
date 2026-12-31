//! Changes commits of the current branch that already exist.

use crate::branches::{self, check_place};
use crate::git::{Git, GitError};
use crate::push::is_protected;
use crate::rebase::{self, Outcome};
use std::collections::HashMap;
use std::path::Path;

/// Commits that are next to each other on the current branch.
#[derive(Clone, Debug)]
pub struct Selection {
    /// The branch and its last commit, as the user saw them.
    place: (String, String),
    newest: String,
    oldest: String,
    /// The commit before the oldest one. The first commit of a branch has none.
    base: Option<String>,
    /// All messages. The oldest is first.
    pub message: String,
    /// The first line of each message. The newest is first, as in the log.
    pub subjects: Vec<String>,
    /// The number of commits that get a new hash or go away, and that a remote branch has.
    pub pushed: usize,
}

fn error(output: impl Into<String>) -> GitError {
    GitError { command: "git rebase".into(), output: output.into() }
}

/// Finds out if the app can change these commits.
pub fn check(git: &Git, hashes: &[String]) -> Result<Selection, GitError> {
    rebase::check_ready(git)?;
    let place = branches::place(git)?;
    let args = ["log", "--no-walk", "--stdin", "-z", "--encoding=UTF-8", "--format=%H%x1f%P%x1f%s%x1f%B"];
    let out = git.run_input(&args, hashes.join("\n").into_bytes())?;
    let out = String::from_utf8_lossy(&out);
    let commits: HashMap<&str, Vec<&str>> = out
        .split('\0')
        .filter_map(|commit| commit.split_once('\x1f'))
        .map(|(hash, rest)| (hash, rest.splitn(3, '\x1f').collect()))
        .collect();
    let has_merge = |range: &str| Ok::<_, GitError>(git.text(&["rev-list", "--count", "--merges", range])? != "0");
    let merge = "A merge commit is among these commits or after them. The app cannot change the history before it.";
    if commits.values().any(|commit| commit[0].contains(' ')) {
        return Err(error(merge));
    }
    // Go from the newest commit back, as long as the parent is also selected.
    let is_parent = |hash: &str| commits.values().any(|commit| commit[0] == hash);
    let newest = commits.keys().copied().find(|hash| !is_parent(hash)).unwrap_or_default();
    let mut chain = vec![];
    let mut next = newest;
    while let Some(commit) = commits.get(next) {
        chain.push((next, commit));
        next = commit[0];
    }
    if chain.is_empty() || chain.len() != commits.len() {
        return Err(error("Select commits that are next to each other."));
    }
    if git.run(&["merge-base", "--is-ancestor", newest, "HEAD"]).is_err() {
        return Err(error("The app can change only commits of the current branch."));
    }
    if has_merge(&format!("{newest}..HEAD"))? {
        return Err(error(merge));
    }
    let oldest = chain[chain.len() - 1].0;
    let base = Some(next.to_string()).filter(|base| !base.is_empty());
    // The log hides the parents of the last commit in a shallow clone, but the commit itself has them.
    if base.is_none() && git.text(&["cat-file", "commit", oldest])?.lines().any(|line| line.starts_with("parent ")) {
        return Err(error("This clone does not have the older history. Get it with `git fetch --unshallow`."));
    }
    rebase::check_files(git, newest, newest)?;

    let remotes = branches::remotes(git)?;
    let found = git.text(&["for-each-ref", "--contains", oldest, "--format=%(refname:lstrip=2)", "refs/remotes"])?;
    let is_protected = |label: &&str| {
        let name = |remote: &String| label.strip_prefix(remote.as_str())?.strip_prefix('/').map(is_protected);
        remotes.iter().any(|remote| name(remote) == Some(true))
    };
    if let Some(label) = found.lines().find(is_protected) {
        return Err(error(format!("{label} already has this commit, and does not allow a force push.")));
    }
    let range = base.as_ref().map_or("HEAD".into(), |base| format!("{base}..HEAD"));
    let count = |options: &[&str]| -> Result<usize, GitError> {
        Ok(git.text(&[&["rev-list", "--count", &range], options].concat())?.parse().unwrap_or(0))
    };
    let pushed = count(&[])? - count(&["--not", "--remotes"])?;

    let messages: Vec<&str> = chain.iter().rev().map(|(_, commit)| commit[2].trim_end()).collect();
    Ok(Selection {
        place,
        newest: newest.into(),
        oldest: oldest.into(),
        base,
        message: messages.join("\n\n"),
        subjects: chain.iter().map(|(_, commit)| commit[1].to_string()).collect(),
        pushed,
    })
}

/// Puts one commit with this message in the place of the selected ones.
pub fn replace(git: &Git, selection: &Selection, message: &str) -> Result<Outcome, GitError> {
    check_place(git, &selection.place)?;
    let message = message.replace("\r\n", "\n");
    if message.trim().is_empty() {
        return Err(error("Type a commit message."));
    }
    let author =
        git.text(&["log", "-1", "--date=raw", "--encoding=UTF-8", "--format=%an%n%ae%n@%ad", &selection.oldest])?;
    let mut author = author.lines();
    let mut commit = git.clone();
    for key in ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "GIT_AUTHOR_DATE"] {
        commit = commit.with_env(key, Path::new(author.next().unwrap_or_default()));
    }
    let tree = format!("{}^{{tree}}", selection.newest);
    let mut args = vec!["-c", "i18n.commitEncoding=UTF-8", "commit-tree", &tree];
    if let Some(base) = &selection.base {
        args.extend(["-p", base]);
    }
    if git.text(&["config", "--type=bool", "commit.gpgSign"]).is_ok_and(|on| on == "true") {
        args.push("-S");
    }
    let new = commit.run_input(&args, format!("{}\n", message.trim_end()).into_bytes())?;
    let new = String::from_utf8_lossy(&new);
    rebase::start_with(git, new.trim(), &selection.newest)
}

/// Removes the selected commits and their changes.
pub fn drop(git: &Git, selection: &Selection) -> Result<Outcome, GitError> {
    check_place(git, &selection.place)?;
    let Some(base) = &selection.base else {
        return Err(error("The app cannot drop the first commit of a branch."));
    };
    rebase::start_with(git, base, &selection.newest)
}
