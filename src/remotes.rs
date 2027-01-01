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
        // Git 2.34 does not accept `--` here.
        git.run(&["remote", "rename", &old.name, name])?;
    }
    if url != old.url {
        // A remote can have more URLs, and `git remote set-url` then fails. This changes only the first one.
        let key = format!("remote.{name}.url");
        let result = git.run(&["config", "--fixed-value", &key, url, &old.url]);
        hidden(url, hidden(&old.url, result))?;
    }
    Ok(())
}

/// Removes the entry and its remote branches from this repository.
pub fn remove(git: &Git, name: &str) -> Result<(), GitError> {
    git.run(&["remote", "remove", name]).map(drop)
}

pub fn fetch(git: &Git, name: &str, cancel: &Cancel) -> Result<(), GitError> {
    let url = git.text(&["config", "--get", &format!("remote.{name}.url")]).unwrap_or_default();
    hidden(&url, run_remote(git, &["fetch", "--prune", "--", name], cancel))
}

fn hidden<T>(url: &str, result: Result<T, GitError>) -> Result<(), GitError> {
    let hide = |text: String| hide_password_in(&text, url);
    result.map(drop).map_err(|error| GitError { command: hide(error.command), output: hide(error.output) })
}

/// Finds the user name and the password in a URL such as `https://name:password@host/path`, and returns the start of
/// the password and its end.
fn password(url: &str) -> Option<(usize, usize)> {
    let start = url.find("://")? + 3;
    let rest = &url[start..];
    let host = rest.split('/').next()?;
    let end = match host.rfind('@') {
        Some(end) => end,
        // Without an `@`, this is a port, or a password with a slash that has no escape.
        None if host.rsplit(':').next()?.bytes().all(|byte| byte.is_ascii_digit()) => return None,
        None => rest.rfind('@')?,
    };
    let colon = rest[..end].find(':')?;
    Some((start + colon + 1, start + end))
}

/// Replaces the password in a URL.
pub fn hide_password(url: &str) -> String {
    password(url).map_or(url.into(), |(start, end)| format!("{}***{}", &url[..start], &url[end..]))
}

/// Replaces the password in each URL of a text. In a web address, a user name alone can be a token.
pub fn hide_passwords(text: &str) -> String {
    let mut hidden = String::new();
    let mut starts = text.match_indices("://").map(|(start, _)| start).peekable();
    hidden += &text[..starts.peek().copied().unwrap_or(text.len())];
    while let Some(start) = starts.next() {
        let part = &text[start..starts.peek().copied().unwrap_or(text.len())];
        let (url, rest) = part.split_at(part.find(char::is_whitespace).unwrap_or(part.len()));
        let host = url[3..].split('/').next().unwrap_or_default();
        let is_web = text[..start].ends_with("http") || text[..start].ends_with("https");
        match host.rsplit_once('@') {
            Some((user, _)) if is_web && !user.contains(':') => hidden += &format!("://***{}", &url[3 + user.len()..]),
            _ => hidden += &hide_password(url),
        }
        hidden += rest;
    }
    hidden
}

/// Replaces the password of a URL in an output of Git, also in other URLs with the same user.
pub fn hide_password_in(text: &str, url: &str) -> String {
    let Some((start, end)) = password(url) else { return text.into() };
    let user = url.find("://").map_or(0, |i| i + 3);
    text.replace(&url[user..=end], &format!("{}***@", &url[user..start]))
}
