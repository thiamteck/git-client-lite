use crate::git::{Git, GitError};
use crate::status::{Entry, Kind};
use crate::text::{Content, MAX_SIZE, decode};
use crate::words;
use std::ops::{Range, RangeInclusive};
use std::{fs, thread};

/// A changed block. Line numbers start at 1, as in the output of Git.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hunk {
    pub old_start: usize,
    pub old_lines: usize,
    pub new_start: usize,
    pub new_lines: usize,
}

impl Hunk {
    /// Returns the number of committed lines above the block, and at its end. An edit does not change them.
    pub fn old_range(&self) -> (usize, usize) {
        range(self.old_start, self.old_lines)
    }

    /// Returns the same for the lines on disk. A commit does not change them.
    pub fn new_range(&self) -> (usize, usize) {
        range(self.new_start, self.new_lines)
    }
}

/// For an empty range, Git gives the line before it.
fn range(start: usize, lines: usize) -> (usize, usize) {
    let above = start - (lines > 0) as usize;
    (above, above + lines)
}

/// Finds the committed lines for lines on the disk. A changed line stands for all old lines of its block, and a new line
/// for none.
pub fn committed_lines(hunks: &[Hunk], lines: RangeInclusive<usize>) -> Option<RangeInclusive<usize>> {
    let (start, end) = (lines.start() - 1, *lines.end());
    let mut found = vec![];
    // The first lines after the last block.
    let (mut old, mut new) = (0, 0);
    for hunk in hunks {
        let ((old_start, old_end), (new_start, new_end)) = (hunk.old_range(), hunk.new_range());
        found.push((old + start.max(new) - new, (old + end.min(new_start)).saturating_sub(new)));
        if start < new_end && new_start < end {
            found.push((old_start, old_end));
        }
        (old, new) = (old_end, new_end);
    }
    found.push((old + start.max(new) - new, (old + end).saturating_sub(new)));
    found.retain(|(start, end)| start < end);
    Some(found.first()?.0 + 1..=found.last()?.1)
}

/// A changed block with its text: the lines after the `@@` line, as Git writes them.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub hunk: Hunk,
    pub lines: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Mark {
    Added,
    Deleted,
    Changed,
    Conflict,
}

/// How one side of a diff looks.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct Side {
    /// Colored lines. The first line is 0.
    pub marks: Vec<(usize, Mark)>,
    /// Empty space that keeps both sides at the same height: the number of lines above it, and its size.
    pub gaps: Vec<(usize, usize)>,
    /// The changed words: the line, and the bytes in it.
    pub words: Vec<(usize, Range<usize>)>,
}

/// The old lines of a block, for a diff in one column.
#[derive(Clone, Debug, PartialEq)]
pub struct OldLines {
    /// The number of new lines above the block, and up to its end.
    pub above: usize,
    pub below: usize,
    /// Has no line end after its last line, and no tabs, because the editor cannot show a tab there.
    pub text: String,
}

/// Returns the old lines of each block that has some.
pub fn old_lines(hunks: &[Hunk], old: &str) -> Vec<OldLines> {
    let lines: Vec<&str> = old.lines().collect();
    let changed = hunks.iter().filter(|hunk| hunk.old_lines > 0);
    changed
        .map(|hunk| {
            let ((start, end), (above, below)) = (hunk.old_range(), hunk.new_range());
            // Another program can shorten the file between the diff and the read.
            let end = end.min(lines.len());
            OldLines { above, below, text: with_spaces(&lines[start.min(end)..end].join("\n")) }
        })
        .collect()
}

/// The number of characters between two tab stops.
pub const TAB_WIDTH: usize = 4;

fn with_spaces(text: &str) -> String {
    let (mut result, mut column) = (String::with_capacity(text.len()), 0);
    for c in text.chars() {
        match c {
            '\t' => {
                let size = TAB_WIDTH - column % TAB_WIDTH;
                result.extend(std::iter::repeat_n(' ', size));
                column += size;
            }
            _ => {
                result.push(c);
                column = if c == '\n' { 0 } else { column + 1 };
            }
        }
    }
    result
}

#[derive(Clone, Debug)]
pub struct FileDiff {
    pub old: Content,
    pub new: Content,
    pub left: Side,
    pub right: Side,
    pub old_lines: Vec<OldLines>,
    /// Empty if one side is missing, or if the editor counts the lines in a different way.
    pub blocks: Vec<Block>,
    /// The ID of the committed file, if the file has blocks.
    pub base: String,
}

pub fn parse_hunks(diff: &[u8]) -> Vec<Hunk> {
    diff.split(|byte| *byte == b'\n').filter_map(parse_hunk).collect()
}

fn parse_hunk(line: &[u8]) -> Option<Hunk> {
    if !line.starts_with(b"@@ -") {
        return None;
    }
    let line = String::from_utf8_lossy(line);
    let mut ranges = line.split(' ').skip(1).map(|range| {
        let (start, count) = range[1..].split_once(',').unwrap_or((&range[1..], "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    });
    let ((old_start, old_lines), (new_start, new_lines)) = (ranges.next()??, ranges.next()??);
    Some(Hunk { old_start, old_lines, new_start, new_lines })
}

/// Splits the diff of one file into its blocks.
pub fn parse_blocks(diff: &[u8]) -> Vec<Block> {
    let mut blocks: Vec<Block> = vec![];
    for line in diff.split_inclusive(|byte| *byte == b'\n') {
        // Each line of a block has a sign before its text, so no text looks like the start of a block.
        if let Some(hunk) = parse_hunk(line) {
            blocks.push(Block { hunk, lines: vec![] });
        } else if let Some(block) = blocks.last_mut() {
            block.lines.extend(line);
        }
    }
    blocks
}

pub fn sides(hunks: &[Hunk]) -> (Side, Side) {
    let (mut left, mut right) = (Side::default(), Side::default());
    for hunk in hunks {
        let mark = match (hunk.old_lines, hunk.new_lines) {
            (0, _) => Mark::Added,
            (_, 0) => Mark::Deleted,
            _ => Mark::Changed,
        };
        let fill = |side: &mut Side, start: usize, lines: usize, other: usize| {
            side.marks.extend((0..lines).map(|i| (start - 1 + i, mark)));
            if other > lines {
                // For an empty range, Git gives the line before it.
                let above = if lines == 0 { start } else { start - 1 + lines };
                side.gaps.push((above, other - lines));
            }
        };
        fill(&mut left, hunk.old_start, hunk.old_lines, hunk.new_lines);
        fill(&mut right, hunk.new_start, hunk.new_lines, hunk.old_lines);
    }
    (left, right)
}

/// Compares a changed file on disk with the last commit. Without the spaces, there are no blocks to choose.
pub fn worktree_diff(git: &Git, entry: &Entry, ignore_spaces: bool) -> Result<FileDiff, GitError> {
    match &entry.kind {
        Kind::Added | Kind::Unversioned => return Ok(one_side(Content::Missing, worktree_file(git, &entry.path))),
        Kind::Deleted => return Ok(one_side(file_at(git, "HEAD", &entry.path), Content::Missing)),
        _ => {}
    }
    let old_path = entry.committed_path();
    let blob = format!("HEAD:{old_path}");
    let what = [&blob, "--", &entry.path];
    compare(git, &what, ignore_spaces, || bytes_at(git, "HEAD", old_path), || worktree_bytes(git, &entry.path))
}

/// Returns only the blocks of `worktree_diff`, for a file that is on both sides.
pub fn worktree_blocks(git: &Git, entry: &Entry) -> Result<Vec<Block>, GitError> {
    file_blocks(git, entry).map(|file| file.blocks)
}

/// The changed blocks of a file, with the ID of the committed file.
#[derive(Clone, Debug)]
pub struct FileBlocks {
    pub path: String,
    pub base: String,
    pub blocks: Vec<Block>,
}

pub fn file_blocks(git: &Git, entry: &Entry) -> Result<FileBlocks, GitError> {
    let blob = format!("HEAD:{}", entry.committed_path());
    let diff = git.run(&[&OPTIONS[..], &[&blob, "--", &entry.path]].concat())?;
    Ok(FileBlocks { path: entry.path.clone(), base: parse_base(&diff), blocks: parse_blocks(&diff) })
}

/// Finds the line `index <ID>..<ID> <mode>` above the first block.
fn parse_base(diff: &[u8]) -> String {
    let mut lines = diff.split(|byte| *byte == b'\n').take_while(|line| !line.starts_with(b"@@"));
    let line = lines.find_map(|line| line.strip_prefix(b"index ")).unwrap_or_default();
    String::from_utf8_lossy(line).split("..").next().unwrap_or_default().into()
}

/// Compares a file in two commits. Without a parent, the file is new.
pub fn commit_diff(
    git: &Git,
    parent: Option<&str>,
    commit: &str,
    old_path: &str,
    new_path: &str,
    ignore_spaces: bool,
) -> Result<FileDiff, GitError> {
    let Some(parent) = parent else { return Ok(one_side(Content::Missing, file_at(git, commit, new_path))) };
    let (old, new) = (format!("{parent}:{old_path}"), format!("{commit}:{new_path}"));
    compare(git, &[&old, &new], ignore_spaces, || bytes_at(git, parent, old_path), || bytes_at(git, commit, new_path))
}

fn one_side(old: Content, new: Content) -> FileDiff {
    let (left, right) = Default::default();
    FileDiff { old, new, left, right, old_lines: vec![], blocks: vec![], base: String::new() }
}

/// The user can set `diff.interHunkContext`, which joins blocks.
const OPTIONS: [&str; 8] =
    ["diff", "-U0", "--full-index", "--inter-hunk-context=0", "--text", "--no-color", "--no-ext-diff", "--no-textconv"];

/// Runs the diff and both reads at the same time, because each `git` start takes about 0.1 seconds.
fn compare(
    git: &Git,
    what: &[&str],
    ignore_spaces: bool,
    old: impl FnOnce() -> Result<Vec<u8>, Content> + Send,
    new: impl FnOnce() -> Result<Vec<u8>, Content> + Send,
) -> Result<FileDiff, GitError> {
    let spaces: &[&str] = if ignore_spaces { &["-w", "--ignore-blank-lines"] } else { &[] };
    let (diff, old, new) = thread::scope(|scope| {
        let (old, new) = (scope.spawn(old), scope.spawn(new));
        (git.run(&[&OPTIONS, spaces, what].concat()), old.join().unwrap(), new.join().unwrap())
    });
    let same_lines = [&old, &new].iter().all(|side| side.as_ref().is_ok_and(|bytes| has_git_lines(bytes)));
    let (old, new) = (content(old), content(new));
    if old == Content::Missing || new == Content::Missing {
        return Ok(one_side(old, new));
    }
    let diff = diff?;
    let blocks = parse_blocks(&diff);
    let hunks: Vec<Hunk> = blocks.iter().map(|block| block.hunk).collect();
    let (mut left, mut right) = sides(&hunks);
    let old_lines = if let Content::Text(old) = &old { old_lines(&hunks, old) } else { vec![] };
    if let (Content::Text(old), Content::Text(new)) = (&old, &new) {
        (left.words, right.words) = changed_words(&hunks, old, new);
        if ignore_spaces {
            if same_lines {
                add_hidden_gaps(&hunks, (old, &mut left), (new, &mut right));
            }
            trim_words(old, &mut left.words);
            trim_words(new, &mut right.words);
        }
    }
    Ok(FileDiff {
        old,
        new,
        left,
        right,
        old_lines,
        blocks: if same_lines && !ignore_spaces { blocks } else { vec![] },
        base: parse_base(&diff),
    })
}

/// Adds a gap beside each empty line that is only on one side and that the diff does not show.
fn add_hidden_gaps(hunks: &[Hunk], (old, left): (&str, &mut Side), (new, right): (&str, &mut Side)) {
    let is_blank = |line: &str| line.trim().is_empty();
    let old: Vec<bool> = old.lines().map(is_blank).collect();
    let new: Vec<bool> = new.lines().map(is_blank).collect();
    let changed = hunks.iter().map(|hunk| (hunk.old_range(), hunk.new_range()));
    let (mut i, mut j) = (0, 0);
    for ((old_start, old_end), (new_start, new_end)) in changed.chain([((old.len(), 0), (new.len(), 0))]) {
        // Another program can shorten the file between the diff and the read.
        let (old_start, new_start) = (old_start.min(old.len()), new_start.min(new.len()));
        while i < old_start || j < new_start {
            let line = |lines: &[bool], i: usize, end: usize| lines.get(i).copied().filter(|_| i < end);
            // Between two changes, the lines that are not empty are the same on both sides.
            match (line(&old, i, old_start), line(&new, j, new_start)) {
                (Some(true), Some(false)) | (_, None) => {
                    right.gaps.push((j, 1));
                    i += 1;
                }
                (Some(false), Some(true)) | (None, _) => {
                    left.gaps.push((i, 1));
                    j += 1;
                }
                _ => (i, j) = (i + 1, j + 1),
            }
        }
        (i, j) = (old_end, new_end);
    }
    for side in [left, right] {
        side.gaps.sort();
        side.gaps.dedup_by(|next, gap| {
            next.0 == gap.0 && {
                gap.1 += next.1;
                true
            }
        });
    }
}

/// Removes the spaces around each changed word.
fn trim_words(text: &str, words: &mut Words) {
    let lines: Vec<&str> = text.lines().collect();
    for (line, range) in words.iter_mut() {
        let word = &lines[*line][range.clone()];
        range.start += word.len() - word.trim_start().len();
        range.end = range.start + word.trim().len();
    }
    words.retain(|(_, range)| !range.is_empty());
}

/// A diff with long lines of data has too many words to compare. This is enough for 10,000 changed lines of 100 bytes.
const MAX_WORD_WORK: usize = 100_000_000;

type Words = Vec<(usize, Range<usize>)>;

/// Compares the first old line of each block with its first new line, the second one with the second one, and so on.
fn changed_words(hunks: &[Hunk], old: &str, new: &str) -> (Words, Words) {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let (mut left, mut right, mut work) = (vec![], vec![], 0);
    for hunk in hunks {
        for i in 0..hunk.old_lines.min(hunk.new_lines) {
            let (a, b) = (hunk.old_start - 1 + i, hunk.new_start - 1 + i);
            let (Some(old), Some(new)) = (old.get(a), new.get(b)) else { continue };
            work += old.len() * new.len();
            if work > MAX_WORD_WORK {
                return (left, right);
            }
            let words = words::changed(old, new);
            left.extend(words.0.into_iter().map(|range| (a, range)));
            right.extend(words.1.into_iter().map(|range| (b, range)));
        }
    }
    (left, right)
}

/// Tells if the editor ends a line only where Git does. The editor also ends a line at a single carriage return, and
/// Git finds line ends inside the characters of UTF-16 text.
fn has_git_lines(bytes: &[u8]) -> bool {
    let utf16 = bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]);
    !utf16 && bytes.split(|byte| *byte == b'\r').skip(1).all(|rest| rest.starts_with(b"\n"))
}

pub fn worktree_file(git: &Git, path: &str) -> Content {
    content(worktree_bytes(git, path))
}

pub fn file_at(git: &Git, commit: &str, path: &str) -> Content {
    content(bytes_at(git, commit, path))
}

fn content(bytes: Result<Vec<u8>, Content>) -> Content {
    bytes.map_or_else(|other| other, decode)
}

/// Returns the bytes of a file, or the reason why there are none.
fn worktree_bytes(git: &Git, path: &str) -> Result<Vec<u8>, Content> {
    let file = git.root().join(path);
    match fs::metadata(&file) {
        Ok(data) if data.len() > MAX_SIZE => Err(Content::TooLarge),
        _ => fs::read(&file).map_err(|_| Content::Missing),
    }
}

/// Returns the committed lines for lines of a file in a commit, or on the disk.
pub fn lines_for_history(
    git: &Git,
    commit: Option<&str>,
    path: &str,
    entry: &Entry,
    lines: RangeInclusive<usize>,
) -> Result<Option<RangeInclusive<usize>>, GitError> {
    let error = |output: &str| GitError { command: format!("git log -L {path}"), output: output.into() };
    let bytes = match commit {
        Some(commit) => bytes_at(git, commit, path),
        None => worktree_bytes(git, &entry.path),
    };
    let bytes = bytes.map_err(|_| error("The app cannot read this file."))?;
    if !has_git_lines(&bytes) {
        return Err(error("Git counts the lines of this file in another way."));
    }
    // The editor has one more line after the last line end, and can have an empty line at the top.
    let count = bytes.split_inclusive(|byte| *byte == b'\n').count();
    let lines = (*lines.start()).max(1)..=(*lines.end()).min(count);
    if lines.is_empty() || commit.is_some() {
        return Ok(Some(lines).filter(|lines| !lines.is_empty()));
    }
    // The file can have a change that the app did not see yet.
    let blocks = worktree_blocks(git, entry)?;
    Ok(committed_lines(&blocks.iter().map(|block| block.hunk).collect::<Vec<_>>(), lines))
}

fn bytes_at(git: &Git, commit: &str, path: &str) -> Result<Vec<u8>, Content> {
    git.run(&["cat-file", "blob", &format!("{commit}:{path}")]).map_err(|_| Content::Missing)
}
