//! Lists and changes the tags.

use crate::branches::run_remote;
use crate::git::{Cancel, Git, GitError};

/// Returns the names of all tags. The newest is first.
pub fn list(git: &Git) -> Result<Vec<String>, GitError> {
    let text = git.text(&["for-each-ref", "--sort=-creatordate", "--format=%(refname)", "refs/tags"])?;
    Ok(text.lines().filter_map(|name| name.strip_prefix("refs/tags/")).map(String::from).collect())
}

/// Creates a tag without a message. A signature needs a message, so this ignores `tag.gpgSign`.
pub fn create(git: &Git, name: &str, commit: &str) -> Result<(), GitError> {
    git.run(&["tag", "--no-sign", "--", name, commit]).map(drop)
}

/// Deletes only the local tag.
pub fn delete(git: &Git, name: &str) -> Result<(), GitError> {
    git.run(&["tag", "-d", "--", name]).map(drop)
}

pub fn push(git: &Git, name: &str, remote: &str, cancel: &Cancel) -> Result<(), GitError> {
    run_remote(git, &["push", remote, &format!("refs/tags/{name}")], cancel)
}
