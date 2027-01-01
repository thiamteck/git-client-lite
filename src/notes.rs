//! What the app remembers about one repository. The file is in the `.git` folder, so it disappears with the repository.

use crate::git::{Git, GitError};
use std::collections::BTreeMap;
use std::fs;

const FILE: &str = "git-client-lite.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub sign_off: bool,
    /// The branches with a star (true), and the ones from which the user removed it, by their full name.
    pub stars: BTreeMap<String, bool>,
}

/// Ignores each line that it does not understand.
pub fn parse(text: &str) -> Notes {
    let mut notes = Notes::default();
    for (key, value) in text.lines().filter_map(|line| line.split_once('=')).filter(|(_, value)| !value.is_empty()) {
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
    text
}

pub fn load(git: &Git) -> Notes {
    fs::read_to_string(git.git_path(FILE)).map_or_else(|_| Notes::default(), |text| parse(&text))
}

/// Writes a new file first, so that a crash leaves no half file.
pub fn save(git: &Git, notes: &Notes) -> Result<(), GitError> {
    let (file, new) = (git.git_path(FILE), git.git_path("git-client-lite.txt.new"));
    fs::write(&new, format(notes))
        .and_then(|()| fs::rename(&new, &file))
        .map_err(|error| GitError { command: format!("write {}", file.display()), output: error.to_string() })
}
