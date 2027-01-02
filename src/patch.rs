//! Patches: texts that describe changes, for another copy of the files.

use crate::commit;
use crate::diff::parse_hunks;
use crate::git::{Git, GitError};
use crate::part::Choice;
use crate::status::Entry;
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::Storage::FileSystem::DELETE;

/// The settings of the user cannot change the patch.
pub(crate) const OPTIONS: [&str; 11] = [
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
    if patch.split(|byte| *byte == b'\n').next().is_some_and(|line| line.ends_with(b"\r")) {
        // The files can have Windows line ends of their own.
        // shortcut: one answer for all files of the patch, look at each file if people need a mix
        let (all, names) = (unix_line_ends(&patch, true), unix_line_ends(&patch, false));
        let fits = |patch: &[u8]| run_apply(git, &["--check"], patch).is_ok();
        patch = if !fits(&all) && fits(&names) { names } else { all };
    }
    let new = names(git, &["--numstat"], &patch)?;
    let old = names(git, &["--numstat", "--reverse"], &patch)?;
    run_apply(git, &["--check"], &patch)?;

    apply_or_restore(git, &patch, new.iter().chain(&old))?;

    // Without this, a new file is unversioned, and a renamed file is a deleted and an unversioned one. Do not use
    // `git apply --intent-to-add`: it damages the index in Git 2.34.1.
    let tracked = git.run(&["ls-files", "-z"])?;
    let tracked: HashSet<&[u8]> = tracked.split(|byte| *byte == 0).collect();
    let is_new = |path: &&str| !tracked.contains(path.as_bytes()) && git.is_on_disk(path);
    let new: Vec<&str> = new.iter().map(String::as_str).filter(is_new).collect();
    if !new.is_empty() {
        git.run_paths(&["add", "--intent-to-add", "--force"], &new)?;
    }
    Ok(())
}

/// Git deletes all files before it writes the first one, and then stops at the first error. If it cannot delete a file,
/// it says nothing. So this opens each file first as if to delete it, and keeps its bytes.
fn apply_or_restore<'a>(git: &Git, patch: &[u8], paths: impl Iterator<Item = &'a String>) -> Result<(), GitError> {
    let io_error =
        |path: &str, error: io::Error| GitError { command: "git apply".into(), output: format!("{path}: {error}") };
    let read = |path: &str| match read_deletable(&git.root().join(path)) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        // The folder of a submodule
        Err(_) if git.root().join(path).is_dir() => Ok(None),
        result => result.map(Some).map_err(|error| io_error(path, error)),
    };
    let before: Vec<_> = paths.map(|path| Ok((path, read(path)?))).collect::<Result<_, _>>()?;
    let applied = run_apply(git, &[], patch).and_then(|_| {
        // If Git cannot create the folder of a new file, it says nothing.
        match before.iter().find(|(path, _)| git.root().join(path).ancestors().skip(1).any(Path::is_file)) {
            Some((path, _)) => Err(io_error(path, io::Error::other("Git cannot create this file."))),
            None => Ok(()),
        }
    });
    if let Err(mut error) = applied {
        for (path, bytes) in &before {
            let file = git.root().join(path);
            let result = match bytes {
                Some(bytes) if fs::read(&file).ok().as_ref() != Some(bytes) => {
                    file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&file, bytes))
                }
                None if file.is_file() => fs::remove_file(&file),
                _ => Ok(()),
            };
            if let Err(problem) = result {
                error.output += &format!("\nThe app cannot restore {path}: {problem}");
            }
        }
        return Err(error);
    }
    Ok(())
}

/// Reads a file, if no other program stops its deletion.
fn read_deletable(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    OpenOptions::new().access_mode(GENERIC_READ | DELETE).open(path)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The settings of the user cannot stop or change the patch.
fn run_apply(git: &Git, options: &[&str], patch: &[u8]) -> Result<Vec<u8>, GitError> {
    let fixed = ["--whitespace=nowarn", "--no-ignore-whitespace", "-"];
    git.run_input(&[&["apply"], options, &fixed].concat(), patch.to_vec())
}

/// Returns the paths from `git apply --numstat`.
fn names(git: &Git, options: &[&str], patch: &[u8]) -> Result<Vec<String>, GitError> {
    let out = run_apply(git, &[options, &["-z"]].concat(), patch)?;
    let paths = out.split(|byte| *byte == 0).filter_map(|line| line.splitn(3, |byte| *byte == b'\t').nth(2));
    Ok(paths.map(|path| String::from_utf8_lossy(path).into()).collect())
}

/// Changes the line ends of all lines, or only of the lines that are not content.
fn unix_line_ends(patch: &[u8], content: bool) -> Vec<u8> {
    let mut out = vec![];
    // The old and the new lines that are left in this block. A line of content can look like a name, such as `--- a`.
    let (mut old, mut new) = (0, 0);
    for line in patch.split_inclusive(|byte| *byte == b'\n') {
        let is_content = old + new > 0 && matches!(line[0], b' ' | b'+' | b'-');
        if is_content {
            old -= (old > 0 && line[0] != b'+') as usize;
            new -= (new > 0 && line[0] != b'-') as usize;
        } else if let Some(hunk) = parse_hunks(line).first() {
            (old, new) = (hunk.old_lines, hunk.new_lines);
        }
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
