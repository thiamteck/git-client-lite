use crate::common::TestRepo;
use git_client_lite::diff::{Mark, Side};
use git_client_lite::merge::{
    Loaded, Merge, Take, abort, accept, apply, blocks, button_at, edited_outside, load, sides, take,
};

fn loaded(repo: &TestRepo, path: &str) -> Merge {
    match load(&repo.git, path).unwrap() {
        Loaded::Merge(merge) => merge,
        Loaded::Notice(text) => panic!("{text}"),
    }
}

fn taken(merge: &Merge, choice: Take) -> String {
    let mut text = merge.result.clone();
    let (range, new) = take(merge, &text, &blocks(&text)[0], choice);
    text.replace_range(range, &new);
    text
}

#[test]
fn takes_each_side_of_a_block() {
    let base = "one\r\ntwo\r\nthree\r\nfour\r\n";
    let yours = base.replace("two", "mine");
    let theirs = base.replace("two", "other").replace("four", "FOUR");
    let repo = TestRepo::merge_of(&[("a b.txt", base)], &[("a b.txt", &yours)], &[("a b.txt", &theirs)]);
    let merge = loaded(&repo, "a b.txt");
    let start = "one\r\n<<<<<<< yours\r\nmine\r\n||||||| base\r\ntwo\r\n=======\r\nother\r\n>>>>>>> theirs\r\n";
    assert_eq!(merge.result, format!("{start}three\r\nFOUR\r\n"));
    assert_eq!(taken(&merge, Take::Yours), "one\r\nmine\r\nthree\r\nFOUR\r\n");
    assert_eq!(taken(&merge, Take::Theirs), "one\r\nother\r\nthree\r\nFOUR\r\n");
    assert_eq!(taken(&merge, Take::Both), "one\r\nmine\r\nother\r\nthree\r\nFOUR\r\n");
    // The temporary files are gone.
    let mut files = std::fs::read_dir(repo.git.git_path("")).unwrap().flatten();
    assert!(!files.any(|file| file.file_name().to_string_lossy().starts_with("lite-")));
}

#[test]
fn line_ends_are_the_ones_on_disk() {
    let repo = TestRepo::conflict();
    repo.sh(&["config", "core.autocrlf", "true"]);
    assert_eq!(taken(&loaded(&repo, "a"), Take::Both), "main\r\nside\r\n");
}

#[test]
fn a_missing_line_end_stays_missing() {
    let repo = TestRepo::merge_of(&[("a", "x\nbase")], &[("a", "x\nmine")], &[("a", "x\nother\n")]);
    let merge = loaded(&repo, "a");
    assert_eq!(taken(&merge, Take::Yours), "x\nmine");
    assert_eq!(taken(&merge, Take::Theirs), "x\nother\n");
}

#[test]
fn both_sides_added_the_file() {
    let repo = TestRepo::merge_of(&[("x", "")], &[("x", ""), ("a", "mine\n")], &[("x", ""), ("a", "other\n")]);
    assert_eq!(taken(&loaded(&repo, "a"), Take::Both), "mine\nother\n");
}

#[test]
fn one_side_deleted_the_file() {
    let repo = TestRepo::merge_of(&[("a", "base\n"), ("x", "")], &[("x", "")], &[("a", "other\n"), ("x", "")]);
    let Loaded::Notice(text) = load(&repo.git, "a").unwrap() else { panic!() };
    assert_eq!(text, "Your branch deleted this file, and the other branch changed it. Accept one side.");
    accept(&repo.git, "a", Take::Yours).unwrap();
    assert!(!repo.git.is_on_disk("a"));
    assert_eq!(repo.sh(&["ls-files", "-u"]), "");
    abort(&repo.git).unwrap();
    assert!(repo.git.run(&["merge", "side"]).is_err());
    accept(&repo.git, "a", Take::Theirs).unwrap();
    assert_eq!(repo.sh(&["show", ":a"]), "other");
}

#[test]
fn accepts_one_side_of_a_changed_file() {
    for (take, content) in [(Take::Yours, "main\n"), (Take::Theirs, "side\n")] {
        let repo = TestRepo::conflict();
        accept(&repo.git, "a", take).unwrap();
        assert_eq!(repo.read("a"), content);
        assert_eq!(repo.sh(&["ls-files", "-u"]), "");
    }
}

#[test]
fn refuses_files_that_it_cannot_write_again() {
    let notice = |yours: &[u8], theirs: &[u8]| {
        let repo = TestRepo::merge_of(&[("a", "base\n")], &[("a", yours)], &[("a", theirs)]);
        matches!(load(&repo.git, "a").unwrap(), Loaded::Notice(_))
    };
    assert!(notice(b"mine\0\n", b"other\n"));
    // Two different encodings. A file with only ASCII characters fits to each encoding.
    assert!(notice("\u{FEFF}mine\n".as_bytes(), "订单\n".as_bytes()));
    assert!(!notice("\u{FEFF}mine\n".as_bytes(), b"other\n"));
}

#[test]
fn applies_the_result() {
    let repo = TestRepo::merge_of(&[("a", "base\n")], &[("a", "\u{FEFF}mine\n")], &[("a", "other\n")]);
    let merge = loaded(&repo, "a");
    assert!(!edited_outside(&repo.git, "a"));
    apply(&repo.git, "a", "done\n", merge.encoding).unwrap();
    assert_eq!(repo.read("a"), "\u{FEFF}done\n");
    assert_eq!(repo.sh(&["status", "--porcelain"]), "M  a");
}

#[test]
fn finds_an_edit_in_another_program() {
    let repo = TestRepo::conflict();
    assert!(!edited_outside(&repo.git, "a"));
    repo.write("a", "edited\n");
    assert!(edited_outside(&repo.git, "a"));
}

#[test]
fn text_that_looks_like_a_marker_is_not_a_block() {
    assert!(blocks("Title\n=======\n>>>>>>> theirs\n<<<<<<< yours\n").is_empty());
}

#[test]
fn each_block_has_three_buttons() {
    let block = "<<<<<<< yours\nmine\n||||||| base\n=======\nother\n>>>>>>> theirs\n";
    let text = format!("a\n{block}b\n{block}");
    let found = |line| button_at(&text, line).map(|(block, take)| (block.start, take));
    assert_eq!([found(8), found(11), found(13)], [Take::Yours, Take::Both, Take::Theirs].map(|take| Some((8, take))));
    assert_eq!([found(0), found(2), found(3)], [None; 3]);
}

/// Makes sure that the lines with these texts have the same screen line in all panes.
fn assert_aligned(panes: [&str; 3], lines: &[&str]) -> [Side; 3] {
    let sides = sides(&TestRepo::new().git, panes[0], panes[1], panes[2]).unwrap();
    // The editor can show only one gap below each line, and none above line 1.
    for side in &sides {
        assert!(side.gaps.iter().all(|gap| gap.0 > 0) && side.gaps.windows(2).all(|two| two[0].0 < two[1].0));
    }
    for line in lines {
        let row = |i: usize| {
            let line = panes[i].lines().position(|other| other == *line).unwrap();
            line + sides[i].gaps.iter().filter(|gap| gap.0 <= line).map(|gap| gap.1).sum::<usize>()
        };
        assert_eq!([row(0), row(2)], [row(1); 2], "{line}: {sides:?}");
    }
    sides
}

#[test]
fn equal_lines_are_at_the_same_height() {
    let result = "a\n<<<<<<< yours\nmine\n||||||| base\n=======\nother\n>>>>>>> theirs\nb1\nb2\nnew\nd\n";
    let panes = ["a\nmine\nb1\nb2\nd\n", result, "a\nother\nb1\nb2\nnew\nd\n"];
    let sides = assert_aligned(panes, &["a", "b1", "b2", "d"]);
    let conflict: Vec<usize> =
        sides[1].marks.iter().filter(|mark| mark.1 == Mark::Conflict).map(|mark| mark.0).collect();
    assert_eq!(conflict, [1, 2, 3, 4, 5, 6]);
}

#[test]
fn deleted_and_added_lines_keep_the_height() {
    // Yours has lines that the result lost, theirs has other ones, and the result has its own lines.
    assert_aligned(["k\nl1\nl2\nl3\nm\nn\n", "k\nm\nr1\nn\n", "k\nt1\nm\nn\nend\n"], &["k", "m", "n"]);
    assert_aligned(["1\n2\nk\nm\n", "k\nm\n", "k\n3\nm\n"], &["m"]);
    // Line 1 of a pane cannot move down, but the lines below it are correct.
    assert_aligned(["k\nm\n", "new1\nnew2\nmid\nk\nm\n", "mid\nk\nm\n"], &["m"]);
    assert_aligned(["", "a\n", "a\nb\n"], &[]);
}
