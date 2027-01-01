use crate::common::TestRepo;
use git_client_lite::diff::{Block, Hunk, worktree_blocks};
use git_client_lite::part::*;
use git_client_lite::status::{self, Entry, Kind};
use std::fs;

const OLD: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n";
/// Three blocks: three new lines, one deleted line, one new line.
const NEW: &str = "1\n2\nA\nB\nC\n3\n4\n5\n7\n8\nNEW\n9\n10\n11\n12\n";

fn changed(path: &str, old: &str, new: &str) -> TestRepo {
    let repo = TestRepo::new();
    repo.write(path, old);
    repo.commit_all("base");
    repo.write(path, new);
    repo
}

fn entry(repo: &TestRepo, path: &str) -> Entry {
    status::load(&repo.git).unwrap().entries.into_iter().find(|entry| entry.path == path).unwrap()
}

fn blocks(repo: &TestRepo, path: &str) -> Vec<Block> {
    worktree_blocks(&repo.git, &entry(repo, path)).unwrap()
}

fn pick(blocks: &[Block], chosen: &[usize]) -> Vec<Block> {
    chosen.iter().map(|i| blocks[*i].clone()).collect()
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_block_lands_at_its_own_line() {
    let repo = changed("f", OLD, NEW);
    let blocks = blocks(&repo, "f");
    let cases: [(&[usize], &str); 5] = [
        (&[0], "1 2 A B C 3 4 5 6 7 8 9 10 11 12"),
        (&[1], "1 2 3 4 5 7 8 9 10 11 12"),
        (&[2], "1 2 3 4 5 6 7 8 NEW 9 10 11 12"),
        (&[1, 2], "1 2 3 4 5 7 8 NEW 9 10 11 12"),
        (&[0, 2], "1 2 A B C 3 4 5 6 7 8 NEW 9 10 11 12"),
    ];
    for (chosen, expected) in cases {
        repo.sh(&["reset", "-q"]);
        let args = ["apply", "--cached", "--unidiff-zero", "-"];
        repo.git.run_input(&args, patch("f", &pick(&blocks, chosen), false)).unwrap();
        assert_eq!(words(&repo.sh(&["show", ":f"])), expected, "{chosen:?}");
    }
}

#[test]
fn a_reversed_block_fits_the_file_on_disk() {
    let repo = changed("f", OLD, NEW);
    let blocks = blocks(&repo, "f");
    let cases =
        ["1 2 3 4 5 7 8 NEW 9 10 11 12", "1 2 A B C 3 4 5 6 7 8 NEW 9 10 11 12", "1 2 A B C 3 4 5 7 8 9 10 11 12"];
    for (i, expected) in cases.into_iter().enumerate() {
        repo.write("f", NEW);
        let args = ["apply", "--reverse", "--unidiff-zero", "-"];
        repo.git.run_input(&args, patch("f", &pick(&blocks, &[i]), true)).unwrap();
        assert_eq!(words(&repo.read("f")), expected, "{i}");
    }
}

#[test]
fn a_patch_takes_special_names() {
    for path in ["two words", "中文 [1].txt", "dir/b c"] {
        let repo = changed(path, "a\nb\n", "a\nx\n");
        let args = ["apply", "--cached", "--unidiff-zero", "-"];
        repo.git.run_input(&args, patch(path, &blocks(&repo, path), false)).unwrap();
        assert_eq!(repo.sh(&["show", &format!(":{path}")]), "a\nx");
    }
}

#[test]
fn blocks_have_their_text() {
    let repo = changed("f", "a\nb\nx", "@@ -1 +1 @@\nb\ny");
    let texts: Vec<_> = blocks(&repo, "f").into_iter().map(|block| String::from_utf8(block.lines).unwrap()).collect();
    let none = "\\ No newline at end of file\n";
    assert_eq!(texts, ["-a\n+@@ -1 +1 @@\n".to_string(), format!("-x\n{none}+y\n{none}")]);
}

#[test]
fn only_some_files_have_parts() {
    let repo = changed("f", "a\n", "b\n");
    let text = blocks(&repo, "f");
    assert!(has_parts(&Kind::Modified, &text) && has_parts(&Kind::Renamed { from: "e".into() }, &text));
    assert!(!has_parts(&Kind::Added, &text) && !has_parts(&Kind::Conflicted, &text));
    assert!(!has_parts(&Kind::Modified, &[]));
    let write = |text: &str| {
        let units = "\u{FEFF}".encode_utf16().chain(text.encode_utf16());
        fs::write(repo.git.root().join("f"), units.flat_map(u16::to_le_bytes).collect::<Vec<u8>>()).unwrap();
    };
    write("a\nb\n");
    repo.commit_all("utf16");
    write("a\nx\n");
    assert!(!has_parts(&Kind::Modified, &blocks(&repo, "f")));
}

/// Makes blocks that have only a text.
fn texts(texts: &[&str]) -> Vec<Block> {
    let hunk = Hunk { old_start: 1, old_lines: 0, new_start: 1, new_lines: 1 };
    texts.iter().map(|text| Block { hunk, lines: format!("+{text}\n").into_bytes() }).collect()
}

fn checks(choice: &Choice, blocks: &[Block]) -> Vec<bool> {
    choice.units(blocks).iter().map(|unit| unit.checked).collect()
}

/// Tests what a choice becomes after a change of the file.
fn assert_choice(before: &[(&str, bool)], now: &[&str], carried: &[bool], selected: Option<&[usize]>) {
    let mut choice = Choice::new(&texts(&before.iter().map(|block| block.0).collect::<Vec<_>>()), false);
    for (i, _) in before.iter().enumerate().filter(|(_, block)| block.1) {
        choice.flip(i, None);
    }
    let now = texts(now);
    assert_eq!(checks(&choice, &now), carried);
    assert_eq!(choice.select(&now), selected.map(|chosen| pick(&now, chosen)));
}

#[test]
fn keeps_the_choice_of_moved_blocks() {
    assert_choice(&[("a", true), ("b", false)], &["b", "a"], &[false, true], Some(&[1]));
}

#[test]
fn a_new_block_starts_unchecked() {
    assert_choice(&[("a", true), ("b", false)], &["a", "x", "b"], &[true, false, false], Some(&[0]));
}

#[test]
fn a_checked_block_that_is_gone_stops_the_commit() {
    assert_choice(&[("a", true), ("b", false)], &["b"], &[false], None);
    assert_choice(&[("a", true), ("b", false)], &["a"], &[true], Some(&[0]));
}

#[test]
fn equal_blocks_keep_their_order() {
    assert_choice(&[("}", false), ("}", true)], &["}", "}"], &[false, true], Some(&[1]));
}

#[test]
fn another_equal_block_makes_the_choice_unclear() {
    assert_choice(&[("}", false), ("}", true)], &["}", "}", "}"], &[false; 3], None);
    assert_choice(&[("}", true), ("}", true), ("b", false)], &["}", "}", "}", "b"], &[false; 4], None);
    assert_choice(&[("}", false), ("b", true)], &["}", "}", "b"], &[false, false, true], Some(&[2]));
}

#[test]
fn a_choice_knows_if_it_is_mixed() {
    let blocks = texts(&["a", "b"]);
    let mut choice = Choice::new(&blocks, true);
    assert_eq!(choice.state(), Some(true));
    choice.flip(0, None);
    assert_eq!((choice.state(), checks(&choice, &blocks)), (None, vec![false, true]));
    choice.flip(1, None);
    assert_eq!(choice.state(), Some(false));
    assert_eq!(Choice::new(&[], true).state(), Some(false));
}

fn revert_block(repo: &TestRepo, path: &str, i: usize) -> Result<(), String> {
    let entry = entry(repo, path);
    let block = worktree_blocks(&repo.git, &entry).unwrap().remove(i);
    revert(&repo.git, &entry, &[block]).map_err(|error| error.output)
}

#[test]
fn reverts_only_one_block() {
    let repo = changed("f", OLD, NEW);
    revert_block(&repo, "f", 1).unwrap();
    assert_eq!(words(&repo.read("f")), "1 2 A B C 3 4 5 6 7 8 NEW 9 10 11 12");
    assert_eq!(repo.sh(&["diff", "--cached"]), "");
}

#[test]
fn reverts_only_the_chosen_blocks() {
    // The line ends are mixed, and each other block stays.
    let old: String =
        (0..30).map(|i: usize| format!("{i}{}", if i.is_multiple_of(3) { "\r\n" } else { "\n" })).collect();
    let line = |i: usize| format!("{i}{}", if i.is_multiple_of(3) { "\r\n" } else { "\n" });
    let disk = |changes: &[usize]| {
        let one = |i: usize| match i {
            _ if !changes.contains(&i) => line(i),
            // A change, more lines, no line, and a line with another line end
            3 | 14 => format!("new {i}\r\n"),
            7 => format!("{}more\r\nmore\n", line(i)),
            20 => String::new(),
            _ => format!("new {i}\n"),
        };
        (0..30).map(one).collect::<String>()
    };
    let repo = changed("f", &old, &disk(&[3, 7, 14, 20, 25]));
    let (entry, all) = (entry(&repo, "f"), blocks(&repo, "f"));
    assert_eq!(all.len(), 5);
    let chosen = [0, 2, 4].map(|i| all[i].clone());

    // Another program changes the third block first. Nothing happens then.
    let other = disk(&[3, 7, 14, 20, 25]).replace("new 14", "other");
    repo.write("f", &other);
    assert_eq!(revert(&repo.git, &entry, &chosen).unwrap_err().output, "The file changed. Look at the block again.");
    assert_eq!(repo.read("f"), other);

    repo.write("f", &disk(&[3, 7, 14, 20, 25]));
    revert(&repo.git, &entry, &chosen).unwrap();
    assert_eq!(repo.read("f"), disk(&[7, 20]));
}

#[test]
fn a_moved_block_is_not_reverted() {
    let repo = changed("f", OLD, NEW);
    let (entry, block) = (entry(&repo, "f"), blocks(&repo, "f").remove(1));
    let moved = format!("top\ntop\n{NEW}");
    repo.write("f", &moved);
    let error = revert(&repo.git, &entry, &[block]).unwrap_err();
    assert_eq!(error.output, "The file changed. Look at the block again.");
    assert_eq!(repo.read("f"), moved);
}

#[test]
fn a_revert_keeps_the_line_ends() {
    let windows = |text: &str| text.replace('\n', "\r\n");
    for (auto, committed, disk, expected) in [
        ("true", "1\n2\n3\n".into(), "1\nX\n3\n".into(), "1\n2\n3\n".to_string()),
        ("true", "1\n2\n3\n".into(), windows("1\nX\n3\n"), windows("1\n2\n3\n")),
        ("false", windows("1\n2\n3\n"), windows("1\nX\n3\n"), windows("1\n2\n3\n")),
        // A changed, an added, and a deleted line.
        ("input", "1\n2\n3\n".into(), windows("1\nX\n3\n"), windows("1\n2\n3\n")),
        ("input", "1\n2\n3\n".into(), windows("1\n2\nX\n3\n"), windows("1\n2\n3\n")),
        ("input", "1\n2\n3\n".into(), windows("1\n3\n"), windows("1\n2\n3\n")),
        ("input", windows("1\n2\n3\n"), windows("1\nX\n3\n"), windows("1\n2\n3\n")),
        ("false", "1\r\n2\n3\n".into(), "1\r\nX\n3\n".into(), "1\r\n2\n3\n".into()),
        // The last line has no line end, before or after the change.
        ("true", "1\n2".to_string(), "1\nX\n".to_string(), "1\n2".into()),
        ("false", "1\n2\n".into(), "1\nX".into(), "1\n2\n".into()),
    ] {
        let repo = changed("f", &committed, &disk);
        repo.sh(&["config", "core.autocrlf", auto]);
        repo.sh(&["config", "core.safecrlf", "true"]);
        revert_block(&repo, "f", 0).unwrap();
        assert_eq!(repo.read("f"), expected, "{auto} {disk:?}");
    }
}

#[test]
fn a_revert_does_not_change_mixed_line_ends() {
    let mixed = "1\r\nX\n3\r\n4\n";
    let repo = changed("f", "1\n2\n3\n4\n", mixed);
    repo.sh(&["config", "core.autocrlf", "true"]);
    let error = revert_block(&repo, "f", 0).unwrap_err();
    assert_eq!(error, "Git changes the line ends of other lines in this file. Revert the block in an editor.");
    assert_eq!(repo.read("f"), mixed);
}

#[test]
fn the_last_block_removes_the_file_from_the_list() {
    let repo = changed("f", OLD, NEW);
    repo.sh(&["add", "f"]);
    for left in (0..3).rev() {
        revert_block(&repo, "f", 0).unwrap();
        assert_eq!(status::load(&repo.git).unwrap().entries.len(), (left > 0) as usize);
    }
    assert_eq!(repo.read("f"), OLD);
}

#[test]
fn a_renamed_file_stays_renamed() {
    let repo = changed("f", OLD, OLD);
    repo.sh(&["mv", "f", "new name"]);
    repo.write("new name", &OLD.replace("6\n", "six\n"));
    revert_block(&repo, "new name", 0).unwrap();
    assert_eq!(repo.read("new name"), OLD);
    assert_eq!(entry(&repo, "new name").kind, Kind::Renamed { from: "f".into() });
}

/// Lets a Git filter change `f`, as another program can do at the same time.
fn with_filter(kind: &str, command: &str) -> TestRepo {
    let repo = changed("f", OLD, NEW);
    repo.write(".git/info/attributes", "f filter=other\n");
    repo.sh(&["config", &format!("filter.other.{kind}"), command]);
    repo
}

#[test]
fn a_revert_keeps_a_save_during_the_diff() {
    let repo = with_filter("clean", "cat; test ! -e .git/save || { rm .git/save; echo saved >> f; }");
    let (entry, block) = (entry(&repo, "f"), blocks(&repo, "f").remove(1));
    repo.write(".git/save", "");
    let error = revert(&repo.git, &entry, &[block]).unwrap_err();
    assert_eq!(error.output, "The file changed. Look at the block again.");
    assert_eq!(repo.read("f"), format!("{NEW}saved\n"));
}

#[test]
fn a_revert_keeps_a_save_during_the_write() {
    let repo = with_filter("smudge", "cat; echo saved");
    assert_eq!(revert_block(&repo, "f", 1).unwrap_err(), "The file changed. Look at the block again.");
    assert!(repo.read("f").ends_with("12\nsaved\n"), "{}", repo.read("f"));
}

#[test]
fn a_last_line_without_a_line_end_is_not_the_line_above_it() {
    let repo = changed("f", "x\nb\nb\nb", "X\nb\nb\n");
    let staged = |chosen: &[usize]| {
        repo.sh(&["reset", "-q"]);
        apply(&repo.git, &[], &["--cached"], patch("f", &pick(&blocks(&repo, "f"), chosen), false)).unwrap();
        repo.git.run(&["show", ":f"]).unwrap()
    };
    assert_eq!(staged(&[1]), b"x\nb\nb\n");
    assert_eq!(staged(&[0, 1]), b"X\nb\nb\n");

    let repo = changed("f", "x\nb\nb\n", "X\nb\nb\nb");
    revert_block(&repo, "f", 1).unwrap();
    assert_eq!(repo.read("f"), "X\nb\nb\n");
}

#[test]
fn a_block_can_be_the_complete_file() {
    let repo = changed("f", "a\nb\n", "");
    apply(&repo.git, &[], &["--cached"], patch("f", &blocks(&repo, "f"), false)).unwrap();
    assert_eq!(repo.git.run(&["show", ":f"]).unwrap(), b"");
    repo.sh(&["reset", "-q"]);
    revert_block(&repo, "f", 0).unwrap();
    assert_eq!(repo.read("f"), "a\nb\n");
}
