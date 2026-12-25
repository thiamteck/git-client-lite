use crate::git::{Git, GitError};
use crate::status::{Entry, Kind};
use crate::text::{Content, MAX_SIZE, decode};
use std::{fs, thread};

/// A changed block. Line numbers start at 1, as in the output of Git.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hunk {
    pub old_start: usize,
    pub old_lines: usize,
    pub new_start: usize,
    pub new_lines: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Added,
    Deleted,
    Changed,
    Conflict,
}

/// How one side of a diff looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    /// Colored lines. The first line is 0.
    pub marks: Vec<(usize, Mark)>,
    /// Empty space that keeps both sides at the same height: the number of lines above it, and its size.
    pub gaps: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct FileDiff {
    pub old: Content,
    pub new: Content,
    pub left: Side,
    pub right: Side,
}

pub fn parse_hunks(diff: &[u8]) -> Vec<Hunk> {
    diff.split(|byte| *byte == b'\n')
        .filter(|line| line.starts_with(b"@@ -"))
        .filter_map(|line| {
            let line = String::from_utf8_lossy(line);
            let mut ranges = line.split(' ').skip(1).map(|range| {
                let (start, count) = range[1..].split_once(',').unwrap_or((&range[1..], "1"));
                Some((start.parse().ok()?, count.parse().ok()?))
            });
            let ((old_start, old_lines), (new_start, new_lines)) = (ranges.next()??, ranges.next()??);
            Some(Hunk { old_start, old_lines, new_start, new_lines })
        })
        .collect()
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

/// Compares a changed file on disk with the last commit.
pub fn worktree_diff(git: &Git, entry: &Entry) -> Result<FileDiff, GitError> {
    let old_path = match &entry.kind {
        Kind::Added | Kind::Unversioned => return Ok(one_side(Content::Missing, worktree_file(git, &entry.path))),
        Kind::Deleted => return Ok(one_side(file_at(git, "HEAD", &entry.path), Content::Missing)),
        Kind::Renamed { from } => from,
        _ => &entry.path,
    };
    let blob = format!("HEAD:{old_path}");
    compare(git, &[&blob, "--", &entry.path], || file_at(git, "HEAD", old_path), || worktree_file(git, &entry.path))
}

/// Compares a file in two commits. Without a parent, the file is new.
pub fn commit_diff(
    git: &Git,
    parent: Option<&str>,
    commit: &str,
    old_path: &str,
    new_path: &str,
) -> Result<FileDiff, GitError> {
    let Some(parent) = parent else { return Ok(one_side(Content::Missing, file_at(git, commit, new_path))) };
    let (old, new) = (format!("{parent}:{old_path}"), format!("{commit}:{new_path}"));
    compare(git, &[&old, &new], || file_at(git, parent, old_path), || file_at(git, commit, new_path))
}

fn one_side(old: Content, new: Content) -> FileDiff {
    FileDiff { old, new, left: Side::default(), right: Side::default() }
}

/// Runs the diff and both reads at the same time, because each `git` start takes about 0.1 seconds.
fn compare(
    git: &Git,
    what: &[&str],
    old: impl FnOnce() -> Content + Send,
    new: impl FnOnce() -> Content + Send,
) -> Result<FileDiff, GitError> {
    let options = ["diff", "-U0", "--text", "--no-color", "--no-ext-diff", "--no-textconv"];
    let (diff, old, new) = thread::scope(|scope| {
        let (old, new) = (scope.spawn(old), scope.spawn(new));
        (git.run(&[&options, what].concat()), old.join().unwrap(), new.join().unwrap())
    });
    if old == Content::Missing || new == Content::Missing {
        return Ok(one_side(old, new));
    }
    let (left, right) = sides(&parse_hunks(&diff?));
    Ok(FileDiff { old, new, left, right })
}

pub fn worktree_file(git: &Git, path: &str) -> Content {
    let file = git.root().join(path);
    match fs::metadata(&file) {
        Ok(data) if data.len() > MAX_SIZE => Content::TooLarge,
        _ => fs::read(&file).map_or(Content::Missing, decode),
    }
}

pub fn file_at(git: &Git, commit: &str, path: &str) -> Content {
    git.run(&["cat-file", "blob", &format!("{commit}:{path}")]).map_or(Content::Missing, decode)
}
