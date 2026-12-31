//! A part of a changed file: the blocks that the user selects for a commit, or takes back.

use crate::diff::Block;
use crate::status::Kind;

/// Tells if the user can select single blocks. UTF-16 text has NUL bytes, and Git counts its lines in a different way.
pub fn has_parts(kind: &Kind, blocks: &[Block]) -> bool {
    matches!(kind, Kind::Modified | Kind::Renamed { .. })
        && !blocks.is_empty()
        && blocks.iter().all(|block| !block.lines.contains(&0))
}

/// Builds a patch of the chosen blocks, for the committed file. A patch for `--reverse` fits the file on disk.
///
/// Git trusts the line numbers. The numbers of the diff are wrong if a block is left out.
pub fn patch(path: &str, blocks: &[Block], chosen: &[usize], reverse: bool) -> Vec<u8> {
    // The tab ends a name with spaces. Windows does not allow the characters that Git must quote.
    let mut patch = format!("--- a/{path}\t\n+++ b/{path}\t\n").into_bytes();
    let mut shift = 0;
    // For an empty range, Git gives the line before it.
    let first = |start: usize, lines: usize| start as isize + (lines == 0) as isize;
    let start = |first: isize, lines: usize| (first - (lines == 0) as isize) as usize;
    for block in chosen.iter().map(|i| &blocks[*i]) {
        let mut hunk = block.hunk;
        if reverse {
            hunk.old_start = start(first(hunk.new_start, hunk.new_lines) - shift, hunk.old_lines);
        } else {
            hunk.new_start = start(first(hunk.old_start, hunk.old_lines) + shift, hunk.new_lines);
        }
        shift += hunk.new_lines as isize - hunk.old_lines as isize;
        let numbers = (hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines);
        patch.extend(format!("@@ -{},{} +{},{} @@\n", numbers.0, numbers.1, numbers.2, numbers.3).bytes());
        patch.extend(&block.lines);
    }
    patch
}
