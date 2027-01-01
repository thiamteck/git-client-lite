//! Single rows of a block.

use crate::common::TestRepo;
use git_client_lite::commit::commit;
use git_client_lite::diff::{Block, worktree_blocks};
use git_client_lite::part::*;
use git_client_lite::status::{self, Entry, Kind};
use std::collections::HashMap;

fn changed(old: &str, new: &str) -> TestRepo {
    let repo = TestRepo::new();
    repo.write("f", old);
    repo.commit_all("base");
    repo.write("f", new);
    repo
}

fn entry(repo: &TestRepo) -> Entry {
    status::load(&repo.git).unwrap().entries.remove(0)
}

fn blocks(old: &str, new: &str) -> Vec<Block> {
    let repo = changed(old, new);
    worktree_blocks(&repo.git, &entry(&repo)).unwrap()
}

/// Returns the check of each block or row.
fn checks(choice: &Choice, blocks: &[Block]) -> Vec<bool> {
    choice.units(blocks).iter().map(|unit| unit.checked).collect()
}

/// Commits only these rows, and returns the committed file. The file on disk must not change.
fn commit_rows(repo: &TestRepo, rows: &[(usize, usize)]) -> String {
    let entry = entry(repo);
    let (path, disk) = (entry.path.clone(), repo.read(&entry.path));
    let blocks = worktree_blocks(&repo.git, &entry).unwrap();
    let mut choice = Choice::new(&blocks, false);
    assert!(choice.include(&blocks, rows));
    commit(&repo.git, &[entry], &HashMap::from([(path.clone(), choice)]), "rows", &Default::default()).unwrap();
    assert_eq!(repo.read(&path), disk);
    String::from_utf8(repo.git.run(&["show", &format!("HEAD:{path}")]).unwrap()).unwrap()
}

/// Puts each word on its own line.
fn lines(words: &str) -> String {
    words.split_whitespace().map(|word| format!("{word}\n")).collect()
}

/// The committed words, the words on disk, the rows, and the result.
type Case<'a> = (&'a str, &'a str, &'a [(usize, usize)], &'a str);

#[test]
fn commits_single_rows() {
    let cases: [Case; 9] = [
        ("a 1 2 3 z", "a x y w z", &[(0, 1)], "a 1 y 3 z"),
        ("a 1 2 3 z", "a x y w z", &[(0, 0), (0, 2)], "a x 2 w z"),
        // A row that only deletes, and rows that only add
        ("a 1 2 3 z", "a x z", &[(0, 2)], "a 1 2 z"),
        ("a 1 z", "a x y w z", &[(0, 2)], "a 1 w z"),
        ("a z", "a x y w z", &[(0, 0), (0, 2)], "a x w z"),
        ("1 2", "} }", &[(0, 1)], "1 }"),
        // Several new rows above line 1
        ("z", "x y w z", &[(0, 0), (0, 2)], "x w z"),
        // The first block adds two lines, and is not in the commit.
        ("a b d 1 2", "a n n b d x y", &[(1, 1)], "a b d 1 y"),
        ("1 2 z", "z", &[(0, 0)], "2 z"),
    ];
    for (old, new, rows, expected) in cases {
        let repo = changed(&lines(old), &lines(new));
        assert_eq!(commit_rows(&repo, rows), lines(expected), "{old} | {new} | {rows:?}");
    }
}

#[test]
fn commits_rows_with_windows_line_ends() {
    let windows = |words: &str| lines(words).replace('\n', "\r\n");
    for (auto, old, expected) in
        [("true", lines("a 1 2"), lines("a 1 y")), ("false", windows("a 1 2"), windows("a 1 y"))]
    {
        let repo = changed(&old, &windows("a x y"));
        repo.sh(&["config", "core.autocrlf", auto]);
        assert_eq!(commit_rows(&repo, &[(0, 1)]), expected, "{auto}");
    }
}

#[test]
fn commits_a_row_of_a_renamed_file() {
    let old = lines("1 2 3 4 5 6 7 8 9");
    let repo = changed(&old, &old);
    repo.sh(&["mv", "f", "g"]);
    repo.write("g", &lines("1 2 3 4 five six 7 8 9"));
    assert_eq!(commit_rows(&repo, &[(0, 1)]), lines("1 2 3 4 5 six 7 8 9"));
}

#[test]
fn a_block_without_a_last_line_end_does_not_split() {
    for (old, new) in [("a\n1\n2", "a\nx\ny"), ("a\n1\n2\n", "a\nx\ny"), ("a\n1", "a\n1\n2\n")] {
        let blocks = blocks(old, new);
        assert!(rows(&blocks[0]).is_none());
        let mut choice = Choice::new(&blocks, true);
        assert!(!choice.include(&blocks, &[(0, 1)]));
        assert_eq!(choice, Choice::new(&blocks, true));
    }
    // One row stays a complete block.
    let blocks = blocks("a\n1", "a\nx");
    let mut choice = Choice::new(&blocks, false);
    assert!(choice.include(&blocks, &[(0, 0)]));
    assert_eq!(choice, Choice::new(&blocks, true));
}

/// A block with three rows, and another block. Only the second row and the other block are checked.
fn split() -> (Vec<Block>, Choice) {
    let blocks = blocks(&lines("1 2 3 a b"), &lines("x y w a B"));
    let mut choice = Choice::new(&blocks, true);
    assert!(choice.include(&blocks, &[(0, 1)]));
    (blocks, choice)
}

#[test]
fn the_selected_rows_are_checked() {
    let (blocks, mut choice) = split();
    assert_eq!(checks(&choice, &blocks), [false, true, false, true]);
    let places: Vec<_> = choice.units(&blocks).iter().map(|unit| (unit.block, unit.row)).collect();
    assert_eq!(places, [(0, Some(0)), (0, Some(1)), (0, Some(2)), (1, None)]);
    // Later rows do not change the other checks.
    assert!(choice.include(&blocks, &[(0, 2)]));
    assert_eq!(checks(&choice, &blocks), [false, true, true, true]);
    choice.flip(0, Some(1));
    assert_eq!(checks(&choice, &blocks), [false, false, true, true]);
}

#[test]
fn a_split_stays_until_the_block_changes() {
    let (old, choice) = split();
    let mut moved = old.clone();
    moved.reverse();
    assert_eq!(checks(&choice, &moved), [true, false, true, false]);
    let now = blocks(&lines("1 2 3 a b"), &lines("x Y w a B"));
    assert_eq!(checks(&choice, &now), [false, true]);
    assert_eq!(choice.select(&now), None);
}

#[test]
fn joins_the_rows() {
    let (blocks, mut choice) = split();
    let mut all = choice.clone();
    choice.join(0);
    assert_eq!(checks(&choice, &blocks), [false, true]);
    assert!(all.include(&blocks, &[(0, 0), (0, 2)]));
    assert_eq!(all.state(), Some(true));
    all.join(0);
    assert_eq!(all, Choice::new(&blocks, true));
}

#[test]
fn finds_the_rows_of_lines() {
    // Block 0: lines 2 and 3 become one line. Block 1: two new lines.
    let blocks = blocks(&lines("a 1 2 b d"), &lines("a x b n m d"));
    assert_eq!(rows_at(&blocks, Half::Old, 1..=5), [(0, 0), (0, 1)]);
    assert_eq!(rows_at(&blocks, Half::Old, 3..=3), [(0, 1)]);
    assert_eq!(rows_at(&blocks, Half::New, 2..=4), [(0, 0), (1, 0)]);
    assert_eq!(rows_at(&blocks, Half::New, 3..=3), []);
}

/// A small generator, so that each run has the same numbers.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

#[test]
fn random_rows_land_at_their_lines() {
    // Each file has five random pairs, with a line between them that is only there. So 500 pairs need 100 diffs.
    const FILES: usize = 100;
    let repo = TestRepo::new();
    let mut numbers = Numbers(20270101);
    // Only five different lines, so that many are equal.
    let mut random = |count: usize| (0..count).map(|_| format!("{}\n", numbers.below(5))).collect::<Vec<_>>();
    let mut file = |size: fn(usize) -> usize, i: usize| {
        let pairs = (i * 5..i * 5 + 5).map(|pair| [random(size(pair)), vec![format!("pair {pair}\n")]].concat());
        pairs.collect::<Vec<_>>().concat()
    };
    let old: Vec<_> = (0..FILES).map(|i| file(|pair| pair % 13, i)).collect();
    let new: Vec<_> = (0..FILES).map(|i| file(|pair| pair * 7 % 11, i)).collect();
    for (name, files) in [("base", &old), ("", &new)] {
        files.iter().enumerate().for_each(|(i, file)| repo.write(&i.to_string(), &file.concat()));
        if !name.is_empty() {
            repo.commit_all(name);
        }
    }

    // One diff for each file, with five at the same time.
    let numbered: Vec<usize> = (0..FILES).collect();
    let diff = |i: usize| {
        let entry = Entry { path: i.to_string(), kind: Kind::Modified, on_disk: true };
        (i, worktree_blocks(&repo.git, &entry).unwrap())
    };
    let changes: Vec<(usize, Vec<Block>)> = std::thread::scope(|scope| {
        let parts = numbered.chunks(FILES / 5);
        let threads: Vec<_> =
            parts.map(|part| scope.spawn(|| part.iter().map(|i| diff(*i)).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });

    let (mut patches, mut expected, mut skipped) = (vec![], vec![], 0);
    for (i, blocks) in changes {
        let (mut chosen, mut file, mut next) = (vec![], String::new(), 0);
        for (b, block) in blocks.iter().enumerate() {
            let hunk = block.hunk;
            // For an empty range, Git gives the line before it.
            let from = hunk.old_start - (hunk.old_lines > 0) as usize;
            let to = hunk.new_start - (hunk.new_lines > 0) as usize;
            file += &old[i][next..from].concat();
            for row in 0..hunk.old_lines.max(hunk.new_lines) {
                let (lines, start, count) = if numbers.below(2) == 0 {
                    chosen.push((b, row));
                    (&new[i], to, hunk.new_lines)
                } else {
                    skipped += 1;
                    (&old[i], from, hunk.old_lines)
                };
                if row < count {
                    file += &lines[start + row];
                }
            }
            next = from + hunk.old_lines;
        }
        file += &old[i][next..].concat();
        let mut choice = Choice::new(&blocks, false);
        assert!(choice.include(&blocks, &chosen));
        let selected = choice.select(&blocks).unwrap();
        if !selected.is_empty() {
            patches.extend(patch(&i.to_string(), &selected, false));
        }
        expected.push((i, file));
    }
    assert!(skipped > 500);
    apply(&repo.git, &[], &["--cached"], patches).unwrap();
    repo.sh(&["checkout-index", "--all", "--prefix=out/"]);
    for (i, file) in expected {
        assert_eq!(repo.read(&format!("out/{i}")), file, "{:?} {:?}", old[i], new[i]);
    }
}
