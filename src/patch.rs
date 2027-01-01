//! Patches: texts that describe changes, for another copy of the files.

use crate::commit;
use crate::git::{Git, GitError};
use crate::part::Choice;
use crate::status::Entry;
use std::collections::HashMap;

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
