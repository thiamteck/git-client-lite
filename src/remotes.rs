//! The list of remotes, and its changes.

use crate::branches::{remotes, run_remote};
use crate::git::{Cancel, Git, GitError};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Remote {
    pub name: String,
    /// The first URL, as it is in the configuration.
    pub url: String,
    /// Only if a push goes to another URL.
    pub push_url: Option<String>,
}

pub fn list(git: &Git) -> Result<Vec<Remote>, GitError> {
    let out = git.run_codes(&["config", "-z", "--get-regexp", r"^remote\..*\.(url|pushurl)$"], 0..=1)?;
    let mut urls = HashMap::new();
    for entry in String::from_utf8_lossy(&out).split('\0') {
        let Some((key, url)) = entry.split_once('\n') else { continue };
        urls.entry(key.to_string()).or_insert(url.to_string());
    }
    let names = remotes(git)?.into_iter();
    let remote = |name: String| Remote {
        url: urls.remove(&format!("remote.{name}.url")).unwrap_or_default(),
        push_url: urls.remove(&format!("remote.{name}.pushurl")),
        name,
    };
    Ok(names.map(remote).collect())
}

/// Returns the name and the URL without spaces around them. Git checks the rest of the name.
fn checked<'a>(git: &Git, name: &'a str, url: &'a str) -> Result<(&'a str, &'a str), GitError> {
    let error = |output: &str| Err(GitError { command: "git remote".into(), output: output.into() });
    // Windows keeps the branches of both names in one folder. A rename then fails halfway.
    let is_same = |other: &String| other != name.trim() && other.to_lowercase() == name.trim().to_lowercase();
    if let Some(other) = remotes(git)?.iter().find(|other| is_same(other)) {
        return error(&format!("Only upper and lower case are different from {other}. Use another name."));
    }
    match (name.trim(), url.trim()) {
        ("", _) => error("The name is empty."),
        (_, "") => error("The URL is empty."),
        // Later commands read such a name as an option.
        (name, _) if name.starts_with('-') => error("The name cannot start with a hyphen."),
        both => Ok(both),
    }
}

pub fn add(git: &Git, name: &str, url: &str) -> Result<(), GitError> {
    let (name, url) = checked(git, name, url)?;
    hidden(url, git.run(&["remote", "add", "--", name, url]))
}

/// Changes the name first, because Git can refuse it.
pub fn change(git: &Git, old: &Remote, name: &str, url: &str) -> Result<(), GitError> {
    let (name, url) = checked(git, name, url)?;
    if name != old.name {
        git.run(&["remote", "rename", "--", &old.name, name])?;
    }
    if url != old.url {
        hidden(url, git.run(&["remote", "set-url", "--", name, url]))?;
    }
    Ok(())
}

/// Removes the entry and its remote branches from this repository.
pub fn remove(git: &Git, name: &str) -> Result<(), GitError> {
    git.run(&["remote", "remove", "--", name]).map(drop)
}

pub fn fetch(git: &Git, name: &str, cancel: &Cancel) -> Result<(), GitError> {
    run_remote(git, &["fetch", "--prune", "--", name], cancel)
}

fn hidden(url: &str, result: Result<Vec<u8>, GitError>) -> Result<(), GitError> {
    let hide = |text: String| text.replace(url, &hide_password(url));
    result.map(drop).map_err(|error| GitError { command: hide(error.command), output: hide(error.output) })
}

/// Replaces the password in a URL such as `https://name:password@host/path`.
pub fn hide_password(url: &str) -> String {
    let hide = || {
        let start = url.find("://")? + 3;
        let host = url[start..].split('/').next()?;
        let user = &host[..host.rfind('@')?];
        let colon = start + user.find(':')?;
        Some(format!("{}:***{}", &url[..colon], &url[start + user.len()..]))
    };
    hide().unwrap_or_else(|| url.into())
}
