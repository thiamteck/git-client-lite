//! Adds a path to an ignore file of Git.

use crate::git::{Git, GitError};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};

/// The two files that the user can select.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum File {
    /// The `.gitignore` in the main folder, which is part of the commits.
    Shared,
    /// Only for this computer.
    Local,
}

/// Ignores one unversioned file or folder. The path of a folder ends with a slash.
/// Returns false if another rule wins, so that Git still shows the path.
pub fn add(git: &Git, path: &str, file: File) -> Result<bool, GitError> {
    let name = match file {
        File::Shared => ".gitignore".into(),
        File::Local => git.text(&["rev-parse", "--git-path", "info/exclude"])?,
    };
    let error = |output: String| GitError { command: format!("Change {name}"), output };
    let target = git.root().join(&name);
    let old = match fs::read(&target) {
        Err(e) if e.kind() == ErrorKind::NotFound => vec![],
        old => old.map_err(|e| error(e.to_string()))?,
    };
    if old.starts_with(&[0xFF, 0xFE]) || old.starts_with(&[0xFE, 0xFF]) {
        return Err(error("Git cannot read this file, because it is in UTF-16. Save it in UTF-8 first.".into()));
    }
    // The slash at the start keeps `!` and `#` from being special. Windows does not allow `*`, `?`, and `\` in a name.
    let line = format!("/{}", path.replace('[', "\\["));
    // A line with `!` can cancel the lines before it. Git ignores spaces at the end of a line, but not tabs.
    let text = String::from_utf8_lossy(&old);
    let mut last_rules = text.rsplit('\n').take_while(|rule| !rule.starts_with('!'));
    if !last_rules.any(|rule| rule.trim_end_matches([' ', '\r']) == line) {
        let end = if old.windows(2).any(|bytes| bytes == b"\r\n") { "\r\n" } else { "\n" };
        let start = if old.is_empty() || old.ends_with(b"\n") { "" } else { end };
        let append = || {
            fs::create_dir_all(target.parent().unwrap())?;
            let mut file = OpenOptions::new().create(true).append(true).open(&target)?;
            file.write_all(format!("{start}{line}{end}").as_bytes())
        };
        append().map_err(|e| error(e.to_string()))?;
    }
    Ok(git.run(&["ls-files", "--others", "--exclude-standard", "--", path])?.is_empty())
}
