//! A part of a changed file: the blocks that the user selects for a commit, or takes back.

use crate::diff::{Block, worktree_blocks};
use crate::git::{Git, GitError};
use crate::status::{Entry, Kind};
use std::collections::HashMap;
use std::fs;

/// Tells if the user can select single blocks. UTF-16 text has NUL bytes, and Git counts its lines in a different way.
pub fn has_parts(kind: &Kind, blocks: &[Block]) -> bool {
    kind.has_both_sides() && !blocks.is_empty() && blocks.iter().all(|block| !block.lines.contains(&0))
}

/// Applies a patch from `patch`. The settings of the user cannot stop or change it.
pub fn apply(git: &Git, config: &[&str], options: &[&str], patch: Vec<u8>) -> Result<(), GitError> {
    let fixed = ["--unidiff-zero", "--whitespace=nowarn", "--no-ignore-whitespace", "-"];
    git.run_input(&[config, &["apply"], options, &fixed].concat(), patch).map(drop)
}

/// Builds a patch of the chosen blocks, for the committed file. A patch for `--reverse` fits the file on disk.
///
/// Git trusts the line numbers. The numbers of the diff are wrong if a block is left out.
pub fn patch(path: &str, blocks: &[Block], chosen: &[usize], reverse: bool) -> Vec<u8> {
    // The tab ends a name with spaces. Windows does not allow the characters that Git must quote.
    let mut patch = format!("--- a/{path}\t\n+++ b/{path}\t\n").into_bytes();
    let mut shift = 0;
    // For an empty range, Git gives the line before it. `git apply` starts to search at the new number, so that one
    // must be the exact position. If not, a last line without a line end can fit the equal line above it.
    let first = |start: usize, lines: usize| start as isize + (lines == 0) as isize;
    for block in chosen.iter().map(|i| &blocks[*i]) {
        let mut hunk = block.hunk;
        if reverse {
            hunk.old_start = (first(hunk.new_start, hunk.new_lines) - shift) as usize;
        } else {
            hunk.new_start = (first(hunk.old_start, hunk.old_lines) + shift) as usize;
        }
        shift += hunk.new_lines as isize - hunk.old_lines as isize;
        let numbers = (hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines);
        patch.extend(format!("@@ -{},{} +{},{} @@\n", numbers.0, numbers.1, numbers.2, numbers.3).bytes());
        patch.extend(&block.lines);
    }
    patch
}

fn has_unix_line_end(text: &[u8]) -> bool {
    text.split_inclusive(|byte| *byte == b'\n').any(|line| line.ends_with(b"\n") && !line.ends_with(b"\r\n"))
}

/// Takes back one block in the file on disk. All other lines keep their bytes.
pub fn revert(git: &Git, entry: &Entry, block: &Block) -> Result<(), GitError> {
    let error = |output: &str| GitError { command: "git apply --reverse".into(), output: output.into() };
    let changed = || error("The file changed. Look at the block again.");
    let io_error = |e: std::io::Error| error(&e.to_string());
    let file = git.root().join(&entry.path);
    let old = fs::read(&file).map_err(io_error)?;
    // Git does not refuse a block at the wrong line, so compare the block with the file on disk first.
    let blocks = worktree_blocks(git, entry)?;
    let position = blocks.iter().position(|other| other == block);
    let position = position.ok_or_else(changed)?;

    let mut config = vec!["-c", "core.safecrlf=false"];
    if !old.windows(2).any(|pair| pair == b"\r\n") {
        // With `core.autocrlf=true`, Git writes Windows line ends into the complete file.
        config.extend(["-c", "core.autocrlf=input"]);
    } else if !has_unix_line_end(&old) && !block.lines.contains(&b'\r') {
        // Git removed the Windows line ends for the diff. With `core.autocrlf=input`, it does not write them back.
        config.extend(["-c", "core.autocrlf=true"]);
    }
    let patch = patch(&entry.path, &blocks, &[position], true);
    if fs::read(&file).map_err(io_error)? != old {
        return Err(changed());
    }
    apply(git, &config, &["--reverse"], patch)?;

    let hunk = block.hunk;
    // For an empty range, Git gives the line before it.
    let above = hunk.new_start - (hunk.new_lines > 0) as usize;
    let length = |lines: usize| old.split_inclusive(|byte| *byte == b'\n').take(lines).map(<[u8]>::len).sum();
    let (start, end): (usize, usize) = (length(above), length(above + hunk.new_lines));
    let new = fs::read(&file).map_err(io_error)?;
    let keeps_other_lines =
        |new: &[u8], above: &[u8], below: &[u8]| new.strip_prefix(above).is_some_and(|rest| rest.ends_with(below));
    if !keeps_other_lines(&new, &old[..start], &old[end..]) {
        let bare = |text: &[u8]| text.iter().copied().filter(|byte| *byte != b'\r').collect::<Vec<u8>>();
        if !keeps_other_lines(&bare(&new), &bare(&old[..start]), &bare(&old[end..])) {
            // Another program saved the file at the same time. Do not replace its work.
            return Err(changed());
        }
        fs::write(&file, &old).map_err(io_error)?;
        return Err(error("Git changes the line ends of other lines in this file. Revert the block in an editor."));
    }
    // A staged version keeps the file in the list, also without a change on disk.
    if blocks.len() == 1 && entry.kind == Kind::Modified {
        git.run_paths(&["reset", "--quiet"], &[&entry.path])?;
    }
    Ok(())
}

/// The blocks of a file with their checks, in the order of the file.
///
/// A block has no line number here, because an edit moves the blocks below it.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice(Vec<(Vec<u8>, bool)>);

impl Choice {
    pub fn new(blocks: &[Block], checked: bool) -> Choice {
        Choice(blocks.iter().map(|block| (block.lines.clone(), checked)).collect())
    }

    pub fn flip(&mut self, i: usize) {
        self.0[i].1 ^= true;
    }

    pub fn checks(&self) -> Vec<bool> {
        self.0.iter().map(|block| block.1).collect()
    }

    /// Tells if all blocks or no blocks are checked. A mix gives nothing.
    pub fn state(&self) -> Option<bool> {
        let checked = self.0.iter().filter(|block| block.1).count();
        if checked == 0 { Some(false) } else { (checked == self.0.len()).then_some(true) }
    }

    /// Returns the choice after a change of the file. New blocks, and blocks with an unclear choice, are not checked.
    pub fn carry(&self, blocks: &[Block]) -> Choice {
        let (old, new) = (positions(self.0.iter().map(|block| &block.0)), positions(blocks.iter().map(|b| &b.lines)));
        let mut choice = Choice::new(blocks, false);
        for (text, now) in &new {
            // Only with the same number of equal blocks does their order tell which one the user checked.
            if let Some(before) = old.get(text).filter(|before| before.len() == now.len()) {
                now.iter().zip(before).for_each(|(now, before)| choice.0[*now].1 = self.0[*before].1);
            }
        }
        choice
    }

    /// Returns the positions of the checked blocks for a commit, or nothing if one of them is gone or unclear.
    pub fn select(&self, blocks: &[Block]) -> Option<Vec<usize>> {
        let checks = self.carry(blocks).checks();
        let selected: Vec<usize> = (0..blocks.len()).filter(|i| checks[*i]).collect();
        (selected.len() == self.0.iter().filter(|block| block.1).count()).then_some(selected)
    }
}

/// Returns where each text is.
fn positions<'a>(texts: impl Iterator<Item = &'a Vec<u8>>) -> HashMap<&'a Vec<u8>, Vec<usize>> {
    let mut positions: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, text) in texts.enumerate() {
        positions.entry(text).or_default().push(i);
    }
    positions
}
