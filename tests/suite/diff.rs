use crate::common::TestRepo;
use git_client_lite::diff::*;
use git_client_lite::status::{self, Entry};
use git_client_lite::text::Content;

fn hunk(old_start: usize, old_lines: usize, new_start: usize, new_lines: usize) -> Hunk {
    Hunk { old_start, old_lines, new_start, new_lines }
}

fn entry(repo: &TestRepo, path: &str) -> Entry {
    status::load(&repo.git).unwrap().entries.into_iter().find(|e| e.path == path).unwrap()
}

fn text(text: &str) -> Content {
    Content::Text(text.into())
}

fn lines(range: std::ops::Range<usize>) -> String {
    range.map(|i| format!("line {i}\n")).collect()
}

fn height(content: &Content, side: &Side) -> usize {
    let Content::Text(text) = content else { panic!() };
    text.lines().count() + side.gaps.iter().map(|gap| gap.1).sum::<usize>()
}

#[test]
fn hunk_headers() {
    let diff = b"--- a\n+++ b\n@@ -7 +7,2 @@ fn x\n-a\n+b\n+d\n@@ -0,0 +1,3 @@\n+@@ x\n";
    assert_eq!(parse_hunks(diff), [hunk(7, 1, 7, 2), hunk(0, 0, 1, 3)]);
}

#[test]
fn one_changed_line_becomes_two() {
    let (left, right) = sides(&[hunk(7, 1, 7, 2)]);
    assert_eq!(left, Side { marks: vec![(6, Mark::Changed)], gaps: vec![(7, 1)], words: vec![] });
    assert_eq!(right, Side { marks: vec![(6, Mark::Changed), (7, Mark::Changed)], gaps: vec![], words: vec![] });
}

#[test]
fn lines_added_at_the_top() {
    let (left, right) = sides(&[hunk(0, 0, 1, 3)]);
    assert_eq!(left, Side { marks: vec![], gaps: vec![(0, 3)], words: vec![] });
    assert_eq!(right.marks, [(0, Mark::Added), (1, Mark::Added), (2, Mark::Added)]);
}

#[test]
fn deleted_lines() {
    let (left, right) = sides(&[hunk(5, 2, 4, 0)]);
    assert_eq!(left.marks, [(4, Mark::Deleted), (5, Mark::Deleted)]);
    assert_eq!(right.gaps, [(4, 2)]);
}

#[test]
fn worktree_diff_of_each_kind() {
    let repo = TestRepo::new();
    repo.write("changed", "one\ntwo\n");
    repo.write("gone", "x\n");
    repo.write("old [1]", &lines(0..20));
    repo.commit_all("base");
    repo.write("changed", "one\n2\n");
    repo.delete("gone");
    repo.write("added", "x\n");
    repo.sh(&["add", "added"]);
    repo.sh(&["mv", "old [1]", "new [1]"]);
    repo.write("new [1]", &(lines(0..20) + "more\n"));

    let diff = worktree_diff(&repo.git, &entry(&repo, "changed"), false).unwrap();
    assert_eq!((&diff.old, &diff.new), (&text("one\ntwo\n"), &text("one\n2\n")));
    assert_eq!(diff.left.marks, [(1, Mark::Changed)]);

    let diff = worktree_diff(&repo.git, &entry(&repo, "gone"), false).unwrap();
    assert_eq!((diff.old, diff.new), (text("x\n"), Content::Missing));

    let diff = worktree_diff(&repo.git, &entry(&repo, "added"), false).unwrap();
    assert_eq!((diff.old, diff.new), (Content::Missing, text("x\n")));

    let diff = worktree_diff(&repo.git, &entry(&repo, "new [1]"), false).unwrap();
    assert_eq!(diff.old, text(&lines(0..20)));
    assert_eq!((diff.left.gaps, diff.right.marks), (vec![(20, 1)], vec![(20, Mark::Added)]));
}

#[test]
fn same_height_on_both_sides() {
    let repo = TestRepo::new();
    repo.write("f", &lines(0..60));
    repo.commit_all("base");
    let new = "top\n".to_string()
        + &lines(0..10)
        + "changed\nto\nthree\n"
        + &lines(11..20)
        + &lines(25..40)
        + "one for two\n"
        + &lines(42..60)
        + "end\n";
    repo.write("f", &new);
    let diff = worktree_diff(&repo.git, &entry(&repo, "f"), false).unwrap();
    assert_eq!(height(&diff.old, &diff.left), height(&diff.new, &diff.right));
    assert_eq!(diff.left.gaps[0], (0, 1));
    assert_eq!(diff.left.gaps.len() + diff.right.gaps.len(), 5);
}

#[test]
fn line_ends_are_not_a_change() {
    let repo = TestRepo::new();
    repo.sh(&["config", "core.autocrlf", "true"]);
    repo.write("f", "one\r\ntwo\r\nthree\r\n");
    repo.commit_all("base");
    repo.write("f", "one\r\ntwo\r\nnew\r\n");
    let diff = worktree_diff(&repo.git, &entry(&repo, "f"), false).unwrap();
    assert_eq!(diff.right.marks, [(2, Mark::Changed)]);
}

#[test]
fn first_commit_of_a_repository() {
    let repo = TestRepo::new();
    repo.write("a", "x\n");
    repo.sh(&["add", "a"]);
    let diff = worktree_diff(&repo.git, &entry(&repo, "a"), false).unwrap();
    assert_eq!((diff.old, diff.new), (Content::Missing, text("x\n")));
    repo.commit_all("one");
    let diff = commit_diff(&repo.git, None, "HEAD", "a", "a", false).unwrap();
    assert_eq!((diff.old, diff.new), (Content::Missing, text("x\n")));
    assert_eq!(diff.right, Side::default());
}

#[test]
fn diff_of_a_commit() {
    let repo = TestRepo::new();
    repo.write("a", &lines(0..20));
    repo.commit_all("one");
    repo.sh(&["mv", "a", "b"]);
    repo.write("b", &lines(0..18));
    repo.commit_all("two");
    let diff = commit_diff(&repo.git, Some("HEAD~1"), "HEAD", "a", "b", false).unwrap();
    assert_eq!((diff.old, diff.new), (text(&lines(0..20)), text(&lines(0..18))));
    assert_eq!(diff.right.gaps, [(18, 2)]);
    assert_eq!(file_at(&repo.git, "HEAD~1", "a"), text(&lines(0..20)));
    assert_eq!(file_at(&repo.git, "HEAD", "a"), Content::Missing);
}

#[test]
fn external_diff_is_ignored() {
    let repo = TestRepo::new();
    repo.sh(&["config", "diff.external", "missing-program"]);
    repo.sh(&["config", "color.ui", "always"]);
    repo.write("a", "one\n");
    repo.commit_all("one");
    repo.write("a", "two\n");
    let diff = worktree_diff(&repo.git, &entry(&repo, "a"), false).unwrap();
    assert_eq!(diff.left.marks, [(0, Mark::Changed)]);
}

#[test]
fn folder_entry_is_missing() {
    let repo = TestRepo::new();
    repo.write("folder/a", "x");
    assert_eq!(worktree_file(&repo.git, "folder"), Content::Missing);
    assert_eq!(worktree_file(&repo.git, "folder/a"), text("x"));
}

#[test]
fn pairs_the_lines_of_a_block() {
    let repo = TestRepo::new();
    repo.write("a", "top\r\nlet a = 1;\r\nend\r\n");
    repo.commit_all("one");
    repo.write("a", "top\r\nlet a = 2;\r\nlet b = 1;\r\nend\r\nlast line\r\n");
    let diff = worktree_diff(&repo.git, &entry(&repo, "a"), false).unwrap();
    assert_eq!((diff.left.words, diff.right.words), (vec![(1, 8..9)], vec![(1, 8..9)]));
}

#[test]
fn a_file_has_blocks_only_if_the_editor_counts_the_same_lines() {
    let utf16 = |text: &str| -> Vec<u8> {
        "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect()
    };
    for (old, new, blocks) in [
        (b"a\r\nb\r\n".to_vec(), b"a\r\nX\r\n".to_vec(), 1),
        // The editor also ends a line at a single carriage return.
        (b"a\rb\nd\ne\n".to_vec(), b"a\rb\nd\nE\n".to_vec(), 0),
        (b"a\r\r\nb\n".to_vec(), b"a\r\r\nB\n".to_vec(), 0),
        // A byte of the first character looks like a line end. The changed block has no NUL byte.
        (utf16("上海中国上海"), utf16("上海美国上海"), 0),
    ] {
        let repo = TestRepo::new();
        let file = repo.git.root().join("a");
        std::fs::write(&file, &old).unwrap();
        repo.commit_all("one");
        std::fs::write(&file, &new).unwrap();
        let diff = worktree_diff(&repo.git, &entry(&repo, "a"), false).unwrap();
        assert_eq!(diff.blocks.len(), blocks, "{:?}", diff.old);
        assert!(!diff.right.marks.is_empty());
    }
}

#[test]
fn a_large_diff_has_words_only_at_its_start() {
    let row = |start: usize| (start..start + 100).map(|n| n.to_string()).collect::<Vec<_>>().join(",") + "\n";
    let repo = TestRepo::new();
    repo.write("a", &(1000..4000).map(row).collect::<String>());
    repo.commit_all("one");
    repo.write("a", &(11000..14000).map(row).collect::<String>());
    let diff = worktree_diff(&repo.git, &entry(&repo, "a"), false).unwrap();
    assert_eq!(diff.right.marks.len(), 3000);
    let last = diff.right.words.last().unwrap().0;
    assert!((100..2999).contains(&last), "{last}");
}

#[test]
fn hides_changes_of_spaces() {
    let repo = TestRepo::new();
    let old = "a\nb\n\nq\nlet x = 1;\nk\nd\ne\nf\n";
    repo.write("f", old);
    repo.commit_all("one");
    repo.write("f", "\n \na\n    b\nq\nlet  y=1;\nk\n\t\nd\nE\nf\n\n");
    repo.commit_all("two");
    let diff = commit_diff(&repo.git, Some("HEAD~1"), "HEAD", "f", "f", false).unwrap();
    assert!(diff.left.marks.len() > 2 && !diff.blocks.is_empty());
    let diff = commit_diff(&repo.git, Some("HEAD~1"), "HEAD", "f", "f", true).unwrap();
    assert_eq!(diff.left.marks, [(4, Mark::Changed), (7, Mark::Changed)]);
    assert_eq!(diff.right.marks, [(5, Mark::Changed), (9, Mark::Changed)]);
    // The user cannot see all changes, so there is no choice of blocks.
    assert!(diff.blocks.is_empty());
    // Hidden empty lines have a gap on the other side.
    assert_eq!(diff.left.gaps, [(0, 2), (6, 1), (9, 1)]);
    assert_eq!(diff.right.gaps, [(4, 1)]);
    assert_eq!(height(&diff.old, &diff.left), height(&diff.new, &diff.right));
    // The other spaces in this line are not a changed word.
    assert_eq!(diff.right.words[0], (5, 5..6));
    repo.write("f", old);
    let diff = worktree_diff(&repo.git, &entry(&repo, "f"), true).unwrap();
    assert_eq!(diff.left.marks, [(5, Mark::Changed), (9, Mark::Changed)]);
}

#[test]
fn hides_spaces_in_a_text_with_other_line_numbers() {
    // Git finds a line end in each of these characters, so its line numbers are larger than the text.
    let utf16 = |text: &str| -> Vec<u8> {
        "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect()
    };
    let repo = TestRepo::new();
    let file = repo.git.root().join("a");
    std::fs::write(&file, utf16("上上上上\r\nend 1\r\n")).unwrap();
    repo.commit_all("one");
    std::fs::write(&file, utf16("上上上上\r\nend 2\r\n")).unwrap();
    let diff = worktree_diff(&repo.git, &entry(&repo, "a"), true).unwrap();
    assert_eq!(diff.new, text("上上上上\r\nend 2\r\n"));
    assert!(diff.blocks.is_empty());
}

#[test]
fn lines_before_the_commit() {
    // Line 2 is deleted, lines 5 and 6 are one line now, and two new lines are after line 8.
    let hunks = [hunk(2, 1, 1, 0), hunk(5, 2, 4, 1), hunk(8, 0, 7, 2)];
    let lines = |lines| committed_lines(&hunks, lines);
    assert_eq!([lines(1..=1), lines(2..=2), lines(4..=4)], [Some(1..=1), Some(3..=3), Some(5..=6)]);
    assert_eq!([lines(3..=5), lines(7..=8), lines(7..=9)], [Some(4..=7), None, Some(9..=9)]);
    assert_eq!([lines(1..=20), committed_lines(&[], 3..=4)], [Some(1..=20), Some(3..=4)]);
}

#[test]
fn finds_the_same_committed_lines_as_git() {
    let repo = TestRepo::new();
    repo.write("a", &lines(1..41));
    repo.commit_all("base");
    let mut random = crate::lists::Random(3);
    for _ in 0..60 {
        let mut text: Vec<String> = lines(1..41).lines().map(String::from).collect();
        for _ in 0..1 + random.below(5) {
            let at = random.below(text.len());
            match random.below(3) {
                0 => drop(text.remove(at)),
                1 => text.insert(at, "new".into()),
                _ => text[at] = "changed".into(),
            }
        }
        repo.write("a", &(text.join("\n") + "\n"));
        let hunks: Vec<Hunk> = match status::load(&repo.git).unwrap().entries.first() {
            Some(entry) => worktree_blocks(&repo.git, entry).unwrap().iter().map(|block| block.hunk).collect(),
            None => vec![],
        };
        // Each entry starts with the hash, the committed line, and the line on the disk.
        let blame = repo.sh(&["blame", "--line-porcelain", "a"]);
        let committed = blame.lines().filter_map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            let is_header = fields[0].len() == 40 && fields.len() >= 3 && !fields[0].starts_with("000000");
            is_header.then(|| (fields[1].parse().unwrap(), fields[2].parse().unwrap()))
        });
        for (old, new) in committed.collect::<Vec<(usize, usize)>>() {
            assert_eq!(committed_lines(&hunks, new..=new), Some(old..=old), "{hunks:?}");
        }
    }
}

#[test]
fn old_lines_of_blocks() {
    // Line 1 changed, one line is new, two lines are gone, and the last line has no line end.
    let old = "one\r\ntwo\r\n\tthree 文\r\nfour\r\nfive\r\nsix";
    let hunks = [hunk(1, 1, 1, 2), hunk(2, 0, 4, 1), hunk(3, 2, 4, 0), hunk(6, 1, 6, 1)];
    let old_lines = |above, below, text: &str| OldLines { above, below, text: text.into() };
    let all = [old_lines(0, 2, "one"), old_lines(4, 4, "    three 文\nfour"), old_lines(5, 6, "six")];
    assert_eq!(git_client_lite::diff::old_lines(&hunks, old), all);
    // An empty line is also a line.
    assert_eq!(git_client_lite::diff::old_lines(&[hunk(1, 2, 0, 0)], "\n\na\n"), [old_lines(0, 0, "\n")]);
    // The editor shows no tab there, so spaces go up to the next tab stop.
    let tabs = git_client_lite::diff::old_lines(&[hunk(1, 1, 1, 1)], "\t\tab\tc");
    assert_eq!(tabs, [old_lines(0, 1, "        ab  c")]);
}

#[test]
fn old_lines_complete_the_new_text() {
    let repo = TestRepo::new();
    let mut random = crate::lists::Random(5);
    let edits = |random: &mut crate::lists::Random, lines: &mut Vec<String>| {
        for _ in 0..1 + random.below(6) {
            let at = random.below(lines.len());
            match random.below(4) {
                0 => lines.insert(at, format!("new {}", random.below(5))),
                1 => lines[at] = format!("changed {}", random.below(5)),
                2 => lines[at] += " ",
                _ if lines.len() > 1 => drop(lines.remove(at)),
                _ => {}
            }
        }
    };
    let text = |lines: &[String]| lines.join("\n") + "\n";
    let mut files = vec![];
    for i in 0..40 {
        let old: Vec<String> = (0..1 + random.below(12)).map(|_| format!("line {}", random.below(6))).collect();
        repo.write(&i.to_string(), &text(&old));
        files.push(old);
    }
    repo.commit_all("base");
    for (i, old) in files.iter().enumerate() {
        let mut new = old.clone();
        edits(&mut random, &mut new);
        repo.write(&i.to_string(), &text(&new));
        let entry = Entry { path: i.to_string(), kind: status::Kind::Modified, on_disk: true };
        for ignore_spaces in [false, true] {
            let diff = worktree_diff(&repo.git, &entry, ignore_spaces).unwrap();
            let changed: Vec<usize> = diff.right.marks.iter().map(|mark| mark.0).collect();
            let mut all = vec![];
            for i in 0..=new.len() {
                let blocks = diff.old_lines.iter().filter(|block| block.above == i);
                all.extend(blocks.flat_map(|block| block.text.split('\n').map(String::from)));
                all.extend(new.get(i).filter(|_| !changed.contains(&i)).cloned());
            }
            let trim = |lines: &[String]| lines.iter().map(|line| line.trim().to_string()).collect::<Vec<_>>();
            match ignore_spaces {
                true => assert_eq!(trim(&all), trim(old), "{i}"),
                false => assert_eq!(&all, old, "{i}"),
            }
        }
    }
}
