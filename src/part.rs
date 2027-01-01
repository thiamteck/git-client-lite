//! A part of a changed file: the blocks that the user selects for a commit, or takes back.

use crate::diff::{Block, Hunk, worktree_blocks};
use crate::git::{Git, GitError};
use crate::status::{Entry, Kind};
use std::collections::HashMap;
use std::fs;
use std::ops::RangeInclusive;

/// Tells if the user can select single blocks. UTF-16 text has NUL bytes, and Git counts its lines in a different way.
pub fn has_parts(kind: &Kind, blocks: &[Block]) -> bool {
    kind.has_both_sides() && !blocks.is_empty() && blocks.iter().all(|block| !block.lines.contains(&0))
}

/// Applies a patch from `patch`. The settings of the user cannot stop or change it.
pub fn apply(git: &Git, config: &[&str], options: &[&str], patch: Vec<u8>) -> Result<(), GitError> {
    let fixed = ["--unidiff-zero", "--whitespace=nowarn", "--no-ignore-whitespace", "-"];
    git.run_input(&[config, &["apply"], options, &fixed].concat(), patch).map(drop)
}

/// Builds a patch of blocks or rows, for the committed file. A patch for `--reverse` fits the file on disk.
///
/// Git trusts the line numbers. The numbers of the diff are wrong if a block is left out.
pub fn patch(path: &str, chosen: &[Block], reverse: bool) -> Vec<u8> {
    // The tab ends a name with spaces. Windows does not allow the characters that Git must quote.
    let mut patch = format!("--- a/{path}\t\n+++ b/{path}\t\n").into_bytes();
    let mut shift = 0;
    // For an empty range, Git gives the line before it. `git apply` starts to search at the new number, so that one
    // must be the exact position. If not, a last line without a line end can fit the equal line above it.
    let first = |start: usize, lines: usize| start as isize + (lines == 0) as isize;
    for (i, block) in chosen.iter().enumerate() {
        let mut hunk = block.hunk;
        if reverse {
            hunk.old_start = (first(hunk.new_start, hunk.new_lines) - shift) as usize;
        } else {
            hunk.new_start = (first(hunk.old_start, hunk.old_lines) + shift) as usize;
            // Git inserts each block with the old line 0 at the start of the file, also above the blocks before it.
            hunk.old_start = hunk.old_start.max((i > 0) as usize);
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

fn error(output: &str) -> GitError {
    GitError { command: "git apply --reverse".into(), output: output.into() }
}

fn changed() -> GitError {
    error("The file changed. Look at the block again.")
}

/// Takes back some blocks in the file on disk. All other lines keep their bytes.
pub fn revert(git: &Git, entry: &Entry, blocks: &[Block]) -> Result<(), GitError> {
    // Do nothing if one of several blocks is gone. `revert_block` looks at its own block.
    if blocks.len() > 1 {
        let now = worktree_blocks(git, entry)?;
        if !blocks.iter().all(|block| now.contains(block)) {
            return Err(changed());
        }
    }
    // A block does not move the lines above it, so start with the last one.
    blocks.iter().rev().try_for_each(|block| revert_block(git, entry, block))
}

fn revert_block(git: &Git, entry: &Entry, block: &Block) -> Result<(), GitError> {
    let io_error = |e: std::io::Error| error(&e.to_string());
    let file = git.root().join(&entry.path);
    let old = fs::read(&file).map_err(io_error)?;
    // Git does not refuse a block at the wrong line, so compare the block with the file on disk first.
    let blocks = worktree_blocks(git, entry)?;
    if !blocks.contains(block) {
        return Err(changed());
    }

    let mut config = vec!["-c", "core.safecrlf=false"];
    if !old.windows(2).any(|pair| pair == b"\r\n") {
        // With `core.autocrlf=true`, Git writes Windows line ends into the complete file.
        config.extend(["-c", "core.autocrlf=input"]);
    } else if !has_unix_line_end(&old) && !block.lines.contains(&b'\r') {
        // Git removed the Windows line ends for the diff. With `core.autocrlf=input`, it does not write them back.
        config.extend(["-c", "core.autocrlf=true"]);
    }
    let patch = patch(&entry.path, std::slice::from_ref(block), true);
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

/// Splits a block into its rows. A row is what the diff shows at one height: an old line, a new line, or both.
/// Returns nothing if a line has no line end, because Git then joins it with the next line.
pub fn rows(block: &Block) -> Option<Vec<Block>> {
    let lines: Vec<&[u8]> = block.lines.split_inclusive(|byte| *byte == b'\n').collect();
    if lines.iter().any(|line| line[0] == b'\\') {
        return None;
    }
    let hunk = block.hunk;
    let (old, new) = lines.split_at(hunk.old_lines);
    // For an empty range, Git gives the line before it.
    let range = |start: usize, count: usize, i: usize| match i < count {
        true => (start + i, 1),
        false => (start + count.saturating_sub(1), 0),
    };
    let row = |i: usize| {
        let (old_start, old_lines) = range(hunk.old_start, hunk.old_lines, i);
        let (new_start, new_lines) = range(hunk.new_start, hunk.new_lines, i);
        let lines = [old.get(i), new.get(i)].into_iter().flatten().copied().collect::<Vec<_>>().concat();
        Block { hunk: Hunk { old_start, old_lines, new_start, new_lines }, lines }
    };
    Some((0..row_count(block)).map(row).collect())
}

fn row_count(block: &Block) -> usize {
    block.hunk.old_lines.max(block.hunk.new_lines)
}

/// The side of a diff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Half {
    Old,
    New,
}

/// Returns the block and the row of each of these lines. Lines start at 1.
pub fn rows_at(blocks: &[Block], half: Half, lines: RangeInclusive<usize>) -> Vec<(usize, usize)> {
    let rows = blocks.iter().enumerate().flat_map(|(i, block)| {
        let (start, count) = match half {
            Half::Old => (block.hunk.old_start, block.hunk.old_lines),
            Half::New => (block.hunk.new_start, block.hunk.new_lines),
        };
        (0..count).map(move |row| (start + row, (i, row)))
    });
    rows.filter(|(line, _)| lines.contains(line)).map(|(_, place)| place).collect()
}

/// A block, or a row of a split block, with its own checkbox.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub block: usize,
    pub row: Option<usize>,
    pub hunk: Hunk,
    pub checked: bool,
}

/// The blocks of a file with their checks, in the order of the file. A split block has one check for each row.
///
/// The text tells which block it is, because an edit moves the blocks below it.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice(Vec<(Block, Vec<bool>)>);

impl Choice {
    pub fn new(blocks: &[Block], checked: bool) -> Choice {
        Choice(blocks.iter().map(|block| (block.clone(), vec![checked])).collect())
    }

    pub fn flip(&mut self, block: usize, row: Option<usize>) {
        self.0[block].1[row.unwrap_or(0)] ^= true;
    }

    /// Checks or unchecks everything. Split blocks stay split.
    pub fn set_all(&mut self, checked: bool) {
        self.0.iter_mut().for_each(|block| block.1.fill(checked));
    }

    /// Checks or unchecks some blocks. Split blocks stay split.
    pub fn set_blocks(&mut self, blocks: &[usize], checked: bool) {
        blocks.iter().for_each(|block| self.0[*block].1.fill(checked));
    }

    pub fn blocks(&self) -> Vec<Block> {
        self.0.iter().map(|(block, _)| block.clone()).collect()
    }

    /// Splits the blocks of these rows, and checks the rows. Returns false, and changes nothing, if one of the blocks
    /// cannot split.
    pub fn include(&mut self, blocks: &[Block], rows: &[(usize, usize)]) -> bool {
        let mut chosen: Vec<&Block> = rows.iter().map(|(i, _)| &blocks[*i]).collect();
        chosen.dedup_by_key(|block| std::ptr::from_ref(*block));
        if chosen.iter().any(|block| row_count(block) > 1 && self::rows(block).is_none()) {
            return false;
        }
        for (i, row) in rows {
            let checks = &mut self.0[*i].1;
            if checks.len() != row_count(&blocks[*i]) {
                *checks = vec![false; row_count(&blocks[*i])];
            }
            checks[*row] = true;
        }
        true
    }

    /// Makes one block of its rows again. It is checked if all rows were checked.
    pub fn join(&mut self, block: usize) {
        let checks = &mut self.0[block].1;
        *checks = vec![checks.iter().all(|checked| *checked)];
    }

    pub fn is_split(&self) -> bool {
        self.0.iter().any(|block| block.1.len() > 1)
    }

    /// Tells if all blocks or no blocks are checked. A mix gives nothing.
    pub fn state(&self) -> Option<bool> {
        self.state_of(|_| true)
    }

    /// Returns the state of some blocks.
    pub fn state_of(&self, chosen: impl Fn(usize) -> bool) -> Option<bool> {
        let blocks = self.0.iter().enumerate().filter(|(i, _)| chosen(*i));
        let mut checks = blocks.flat_map(|(_, block)| &block.1);
        let first = checks.next().copied().unwrap_or(false);
        checks.all(|checked| *checked == first).then_some(first)
    }

    /// Returns the choice after a change of the file. New blocks, and blocks with an unclear choice, are not checked.
    ///
    /// If the user edited the file in the app, a block stays checked when it only takes the place of checked blocks.
    pub fn carry(&self, blocks: &[Block], edited: bool) -> Choice {
        let (old, new) =
            (positions(self.0.iter().map(|block| &block.0.lines)), positions(blocks.iter().map(|b| &b.lines)));
        let mut choice = Choice::new(blocks, false);
        for (block, checks) in choice.0.iter_mut().filter(|_| edited) {
            let (start, end) = block.hunk.old_range();
            let first = self.0.partition_point(|(old, _)| old.hunk.old_range().1 < start);
            let mut before = self.0[first..].iter().take_while(|(old, _)| old.hunk.old_range().0 <= end).peekable();
            checks[0] = before.peek().is_some() && before.all(|(_, checks)| checks.iter().all(|checked| *checked));
        }
        for (text, now) in &new {
            // Of several equal blocks, each one must also be at one of its lines. An edit does not move the committed
            // lines, and a commit does not move the lines on the disk.
            let is_same = |(now, before): (&usize, &usize)| {
                let (now, before) = (blocks[*now].hunk, self.0[*before].0.hunk);
                now.old_range().0 == before.old_range().0 || now.new_range().0 == before.new_range().0
            };
            let same = |before: &&Vec<usize>| before.len() == 1 || now.iter().zip(*before).all(is_same);
            if let Some(before) = old.get(text).filter(|before| before.len() == now.len()).filter(same) {
                now.iter().zip(before).for_each(|(now, before)| choice.0[*now].1 = self.0[*before].1.clone());
            }
        }
        choice
    }

    /// Returns all blocks, with the rows in place of each split block.
    pub fn units(&self, blocks: &[Block]) -> Vec<Unit> {
        self.split(blocks).into_iter().map(|(unit, _)| unit).collect()
    }

    fn split(&self, blocks: &[Block]) -> Vec<(Unit, Block)> {
        let mut units = vec![];
        for (i, (block, (_, checks))) in blocks.iter().zip(self.carry(blocks, false).0).enumerate() {
            let rows = rows(block).filter(|_| checks.len() > 1);
            let split = rows.is_some();
            for (row, part) in rows.unwrap_or_else(|| vec![block.clone()]).into_iter().enumerate() {
                let unit = Unit { block: i, row: split.then_some(row), hunk: part.hunk, checked: checks[row] };
                units.push((unit, part));
            }
        }
        units
    }

    /// Returns the checked blocks and rows for a commit, or nothing if one of them is gone or unclear.
    pub fn select(&self, blocks: &[Block]) -> Option<Vec<Block>> {
        let selected: Vec<Block> =
            self.split(blocks).into_iter().filter(|(unit, _)| unit.checked).map(|(_, block)| block).collect();
        let checked = self.0.iter().flat_map(|block| &block.1).filter(|checked| **checked).count();
        (selected.len() == checked).then_some(selected)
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
