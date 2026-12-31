//! Finds the words that changed between two versions of a line.

use std::ops::Range;

/// The words of a longer line do not help the user, and cost time.
const MAX_CHARS: usize = 1000;
/// Two texts with more words have too many pairs to compare.
const MAX_WORDS: usize = 200;

/// Returns the changed parts of both lines, in bytes. If no word is equal, both lists are empty.
pub fn changed(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    if [old, new].iter().any(|line| line.chars().count() > MAX_CHARS) {
        return Default::default();
    }
    let (old, new) = (words(old), words(new));
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (start..old.len() - end, start..new.len() - end);

    let (mut equal_old, mut equal_new) = (vec![true; old.len()], vec![true; new.len()]);
    equal_old[a.clone()].fill(false);
    equal_new[b.clone()].fill(false);
    if a.len() <= MAX_WORDS || b.len() <= MAX_WORDS {
        for (i, j) in common(&old[a], &new[b]) {
            equal_old[start + i] = true;
            equal_new[start + j] = true;
        }
    }
    if !old.iter().zip(&equal_old).any(|(word, equal)| *equal && !word.trim().is_empty()) {
        return Default::default();
    }
    (ranges(&old, &equal_old), ranges(&new, &equal_new))
}

/// Splits a line into runs of letters and digits, runs of spaces, and single other characters.
fn words(line: &str) -> Vec<&str> {
    // Chinese, Japanese, and Korean have no space between words, so each of their characters is a word.
    let is_letter = |c: char| c == '_' || c.is_alphanumeric() && c < '\u{2e80}';
    let (mut words, mut rest) = (vec![], line);
    while let Some(first) = rest.chars().next() {
        let length = if is_letter(first) {
            rest.find(|c| !is_letter(c))
        } else if first.is_whitespace() {
            rest.find(|c: char| !c.is_whitespace())
        } else {
            Some(first.len_utf8())
        };
        let (word, after) = rest.split_at(length.unwrap_or(rest.len()));
        words.push(word);
        rest = after;
    }
    words
}

/// Returns the positions of the longest common sequence.
fn common(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    // The length of the longest common sequence of the words from `i` and from `j` on.
    let mut lengths = vec![vec![0u16; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            lengths[i][j] = match old[i] == new[j] {
                true => lengths[i + 1][j + 1] + 1,
                false => lengths[i + 1][j].max(lengths[i][j + 1]),
            };
        }
    }
    let (mut i, mut j, mut pairs) = (0, 0, vec![]);
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            pairs.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if lengths[i + 1][j] >= lengths[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// Joins the words that are not equal into ranges of bytes.
fn ranges(words: &[&str], equal: &[bool]) -> Vec<Range<usize>> {
    let (mut ranges, mut start) = (Vec::<Range<usize>>::new(), 0);
    for (word, equal) in words.iter().zip(equal) {
        let end = start + word.len();
        match ranges.last_mut() {
            _ if *equal => {}
            Some(range) if range.end == start => range.end = end,
            _ => ranges.push(start..end),
        }
        start = end;
    }
    ranges
}

#[cfg(test)]
// A list with one range is what these tests expect, not a list of numbers.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn finds_changed_words() {
        assert_eq!(changed("return items.size();", "return items.count();"), (vec![13..17], vec![13..18]));
        assert_eq!(changed("a b", "a x b"), (vec![], vec![2..4]));
        assert_eq!(changed("same", "same"), (vec![], vec![]));
        // Nothing is equal except a space, so only the line has a color.
        assert_eq!(changed("one two", "three four"), (vec![], vec![]));
        // Each Chinese character counts as one word. Each has 3 bytes.
        assert_eq!(changed("订单号", "订货号"), (vec![3..6], vec![3..6]));
    }

    #[test]
    fn finds_equal_words_between_two_changes() {
        assert_eq!(changed("(a, keep, b)", "(x, keep, yy)"), (vec![1..2, 10..11], vec![1..2, 10..12]));
        assert_eq!(changed("get(a)", "getAll(a)"), (vec![0..3], vec![0..6]));
        assert_eq!(changed("", "new"), (vec![], vec![]));
        assert_eq!(changed("  x", "x"), (vec![0..2], vec![]));
        assert_eq!(changed("é ü", "é ö"), (vec![3..5], vec![3..5]));
    }

    #[test]
    fn a_long_line_has_no_words() {
        let line = |end: &str| "é".repeat(998) + " " + end;
        assert_eq!(changed(&line("a"), &line("b")), (vec![1997..1998], vec![1997..1998]));
        assert_eq!(changed(&line("a"), &line("bb")), (vec![], vec![]));
    }

    #[test]
    fn a_large_change_is_one_range() {
        let line = |sign: &str| format!("start{}end", format!("{sign}=").repeat(150));
        assert_eq!(changed(&line("+"), &line("-")), (vec![5..305 - 1], vec![5..305 - 1]));
    }
}
