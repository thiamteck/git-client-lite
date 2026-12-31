use crate::common::TestRepo;
use git_client_lite::diff::{Block, worktree_blocks};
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
        repo.git.run_input(&args, patch("f", &blocks, chosen, false)).unwrap();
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
        repo.git.run_input(&args, patch("f", &blocks, &[i], true)).unwrap();
        assert_eq!(words(&repo.read("f")), expected, "{i}");
    }
}

#[test]
fn a_patch_takes_special_names() {
    for path in ["two words", "中文 [1].txt", "dir/b c"] {
        let repo = changed(path, "a\nb\n", "a\nx\n");
        let args = ["apply", "--cached", "--unidiff-zero", "-"];
        repo.git.run_input(&args, patch(path, &blocks(&repo, path), &[0], false)).unwrap();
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
