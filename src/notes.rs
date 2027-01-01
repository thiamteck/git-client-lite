//! What the app remembers about one repository. The file is in the `.git` folder, so it disappears with the repository.
//! All worktrees share the file of the main folder, but each one has its own changelists in its own Git folder.

use crate::git::{Git, GitError};
use crate::lists::Lists;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;

/// The branches that do not allow a force push, if the user did not choose others.
const PROTECTED: &str = "main;master";
const FILE: &str = "git-client-lite.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub sign_off: bool,
    /// The branches with a star (true), and the ones from which the user removed it, by their full name.
    pub stars: BTreeMap<String, bool>,
    pub lists: Lists,
    /// The names that the user typed. An empty text protects no branch.
    pub protected: Option<String>,
}

impl Notes {
    pub fn protected(&self) -> &str {
        self.protected.as_deref().unwrap_or(PROTECTED)
    }
}

/// Ignores each line that it does not understand.
pub fn parse(text: &str) -> Notes {
    let mut notes = Notes::default();
    let lines = text.lines().filter_map(|line| line.split_once('='));
    notes.protected = lines.clone().find(|(key, _)| *key == "protected").map(|(_, value)| value.into());
    let lines = lines.filter(|(_, value)| !value.is_empty());
    notes.lists = Lists::parse(lines.clone());
    for (key, value) in lines {
        match key {
            "sign_off" => notes.sign_off = value == "true",
            "star" | "no_star" => drop(notes.stars.insert(value.into(), key == "star")),
            _ => {}
        }
    }
    notes
}

pub fn format(notes: &Notes) -> String {
    let mut text = format!("sign_off={}\n", notes.sign_off);
    for (name, on) in &notes.stars {
        text += &format!("{}={name}\n", if *on { "star" } else { "no_star" });
    }
    if let Some(names) = &notes.protected {
        text += &format!("protected={names}\n");
    }
    text + &notes.lists.format()
}

pub fn load(git: &Git) -> Result<Notes, GitError> {
    let (own, shared) = (read(&git.git_path(FILE))?, read(&git.common_path(FILE))?);
    let Some(mut shared) = shared else { return Ok(own.unwrap_or_default()) };
    let own = own.unwrap_or_default();
    // A worktree from a version before 0.9.0 has its own values.
    for (name, on) in own.stars {
        shared.stars.entry(name).or_insert(on);
    }
    Ok(Notes { lists: own.lists, protected: shared.protected.or(own.protected), ..shared })
}

pub fn save(git: &Git, notes: &Notes) -> Result<(), GitError> {
    let (own, shared) = (git.git_path(FILE), git.common_path(FILE));
    if own == shared {
        return write(&own, notes);
    }
    let old = read(&shared)?;
    let new = Notes { lists: old.as_ref().map_or_else(Lists::default, |old| old.lists.clone()), ..notes.clone() };
    if old.as_ref() != Some(&new) {
        write(&shared, &new)?;
    }
    write(&own, &Notes { lists: notes.lists.clone(), ..Notes::default() })
}

fn read(file: &Path) -> Result<Option<Notes>, GitError> {
    match fs::read(file) {
        Ok(bytes) => Ok(Some(parse(&String::from_utf8_lossy(&bytes)))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed("read", file, error)),
    }
}

/// Writes a new file first, so that a crash leaves no half file.
fn write(file: &Path, notes: &Notes) -> Result<(), GitError> {
    let new = file.with_extension("txt.new");
    fs::write(&new, format(notes)).and_then(|()| fs::rename(&new, file)).map_err(|error| failed("write", file, error))
}

fn failed(action: &str, file: &Path, error: Error) -> GitError {
    GitError { command: format!("{action} {}", file.display()), output: error.to_string() }
}
