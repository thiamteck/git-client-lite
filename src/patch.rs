//! Patches: texts that describe changes, for another copy of the files.

use crate::commit;
use crate::git::{Git, GitError};
use crate::part::Choice;
use crate::status::Entry;
use std::collections::{HashMap, HashSet};

/// The settings of the user cannot change the patch.
const OPTIONS: [&str; 11] = [
    "--binary",
    "--full-index",
    "-M",
    "-U3",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--submodule=short",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--end-of-options",
];

/// Returns a patch of the changes on the disk. `parts` has the files of which the patch gets only the checked blocks.
pub fn of_changes(git: &Git, entries: &[Entry], parts: &HashMap<String, Choice>) -> Result<Vec<u8>, GitError> {
    let patches = commit::patches(git, entries, parts)?;
    commit::with_changes(git, "lite-patch-index", entries, patches, |changed| {
        changed.run(&[&["diff", "--cached"], &OPTIONS[..], &["HEAD"]].concat())
    })
}

/// Returns a patch of one commit, with its author and message. `git am` can make the commit again.
pub fn of_commit(git: &Git, hash: &str) -> Result<Vec<u8>, GitError> {
    git.run(&[&["show", "--format=email", "--root", "--no-mailmap"], &OPTIONS[..], &[hash]].concat())
}

/// Applies a complete patch to the files on the disk. If one part does not fit, no file changes.
pub fn apply(git: &Git, mut patch: Vec<u8>) -> Result<(), GitError> {
    let run = |patch: &[u8]| {
        git.run_input(&["apply", "--whitespace=nowarn", "--no-ignore-whitespace", "-"], patch.to_vec()).map(drop)
    };
    if patch.split(|byte| *byte == b'\n').next().is_some_and(|line| line.ends_with(b"\r")) {
        let all = unix_line_ends(&patch, true);
        // The files can have Windows line ends of their own.
        // shortcut: one answer for all files of the patch, look at each file if people need a mix
        let names = unix_line_ends(&patch, false);
        patch = match run(&all) {
            Ok(()) => all,
            Err(error) => run(&names).map(|()| names).map_err(|_| error)?,
        };
    } else {
        run(&patch)?;
    }
    // Without this, a new file is unversioned, and a renamed file is a deleted and an unversioned one. Do not use
    // `git apply --intent-to-add`: it damages the index in Git 2.34.1.
    let names = git.run_input(&["apply", "--numstat", "-z", "-"], patch)?;
    let tracked = git.run(&["ls-files", "-z"])?;
    let tracked: HashSet<&[u8]> = tracked.split(|byte| *byte == 0).collect();
    let names = names.split(|byte| *byte == 0).filter_map(|line| line.splitn(3, |byte| *byte == b'\t').nth(2));
    let new: Vec<_> = names.filter(|name| !tracked.contains(name)).map(String::from_utf8_lossy).collect();
    let new: Vec<&str> = new.iter().map(|name| &**name).filter(|name| git.is_on_disk(name)).collect();
    if !new.is_empty() {
        git.run_paths(&["add", "--intent-to-add", "--force"], &new)?;
    }
    Ok(())
}

/// Changes the line ends of all lines, or only of the lines that are not content.
fn unix_line_ends(patch: &[u8], content: bool) -> Vec<u8> {
    let mut out = vec![];
    for line in patch.split_inclusive(|byte| *byte == b'\n') {
        let is_name = line.starts_with(b"--- ") || line.starts_with(b"+++ ");
        let is_content = matches!(line[0], b' ' | b'+' | b'-') && !is_name;
        match line.strip_suffix(b"\r\n").filter(|_| content || !is_content) {
            Some(text) => out.extend([text, b"\n"].concat()),
            None => out.extend(line),
        }
    }
    out
}

/// Makes a file name that Windows accepts.
pub fn file_name(text: &str) -> String {
    let text = text.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), " ");
    let name: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let name = name.trim_end_matches(['.', ' ']);
    // Windows reserves the names of devices, also with an extension.
    let device = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let is_port = |port| device.strip_prefix(port).is_some_and(|number| number.chars().count() == 1);
    let reserved = ["", "CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) && !name.starts_with('.');
    let name = if name.is_empty() || reserved || is_port("COM") || is_port("LPT") { "changes" } else { name };
    format!("{name}.patch")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        let names = [("Login fix", "Login fix"), ("a/b: c?", "a b c"), (".gitignore", ".gitignore"), ("Ä 文.", "Ä 文")];
        for (text, name) in names {
            assert_eq!(file_name(text), format!("{name}.patch"));
        }
        for text in ["", "...", " \n", "CON", "nul.txt", "com1", "LPT9.a.b"] {
            assert_eq!(file_name(text), "changes.patch", "{text:?}");
        }
        assert_eq!(file_name("common"), "common.patch");
        assert_eq!(file_name(&"文".repeat(100)).chars().count(), 66);
    }
}
