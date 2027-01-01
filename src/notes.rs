//! What the app remembers about one repository. The file is in the `.git` folder, so it disappears with the repository.

use crate::git::{Git, GitError};
use crate::lists::Lists;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;

const FILE: &str = "git-client-lite.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub sign_off: bool,
    /// The branches with a star (true), and the ones from which the user removed it, by their full name.
    pub stars: BTreeMap<String, bool>,
    pub lists: Lists,
}

/// Ignores each line that it does not understand.
pub fn parse(text: &str) -> Notes {
    let mut notes = Notes::default();
    let lines = text.lines().filter_map(|line| line.split_once('=')).filter(|(_, value)| !value.is_empty());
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
    text + &notes.lists.format()
}

pub fn load(git: &Git) -> Result<Notes, GitError> {
    let file = git.git_path(FILE);
    match fs::read(&file) {
        Ok(bytes) => Ok(parse(&String::from_utf8_lossy(&bytes))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Notes::default()),
        Err(error) => Err(failed("read", &file, error)),
    }
}

/// Writes a new file first, so that a crash leaves no half file.
pub fn save(git: &Git, notes: &Notes) -> Result<(), GitError> {
    let (file, new) = (git.git_path(FILE), git.git_path("git-client-lite.txt.new"));
    fs::write(&new, format(notes)).and_then(|()| fs::rename(&new, &file)).map_err(|error| failed("write", &file, error))
}

fn failed(action: &str, file: &Path, error: Error) -> GitError {
    GitError { command: format!("{action} {}", file.display()), output: error.to_string() }
}
