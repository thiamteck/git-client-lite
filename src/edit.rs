//! Saves the text of the editor to a file on disk.

use crate::git::{Git, GitError};
use crate::text::{Encoding, decode_exact, encode};
use std::fs;
use std::io::ErrorKind;

/// What the app knows about the file on disk below an edit.
#[derive(Clone)]
pub struct Base {
    bytes: Vec<u8>,
    encoding: Encoding,
}

pub enum Saved {
    Done(Base),
    /// Another program changed the file.
    Changed,
    /// The file is deleted, or it is a link now.
    Gone,
    Conflicts,
}

/// Returns nothing if the app must not edit this file: a link, a binary file, or a text that does not encode back.
pub fn open(git: &Git, path: &str) -> Option<(String, Base)> {
    let file = git.root().join(path);
    if !file.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    let (text, encoding) = decode_exact(&bytes)?;
    Some((text, Base { bytes, encoding }))
}

/// With `replace`, it also writes over a change of another program.
pub fn save(git: &Git, path: &str, base: &Base, text: &str, replace: bool) -> Result<Saved, GitError> {
    let error = |output: String| GitError { command: format!("write {path}"), output };
    let file = git.root().join(path);
    match file.symlink_metadata() {
        Ok(data) if data.is_file() => {}
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(error(e.to_string())),
        _ => return Ok(Saved::Gone),
    }
    let bytes = encode(text, base.encoding)
        .ok_or_else(|| error("The encoding of this file cannot store all characters of the text.".into()))?;
    let disk = fs::read(&file).map_err(|e| error(e.to_string()))?;
    if disk != bytes {
        if !git.run(&["ls-files", "-u", "--", path])?.is_empty() {
            return Ok(Saved::Conflicts);
        }
        if disk != base.bytes && !replace {
            return Ok(Saved::Changed);
        }
        fs::write(&file, &bytes).map_err(|e| error(e.to_string()))?;
    }
    Ok(Saved::Done(Base { bytes, encoding: base.encoding }))
}
