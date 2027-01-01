use crate::common::TestRepo;
use git_client_lite::diff::parse_blocks;
use git_client_lite::git::Git;
use git_client_lite::lists::Lists;
use git_client_lite::notes::{Notes, format, load, parse, save};
use std::collections::BTreeMap;

/// Three lists. The file `a=b` has two blocks, in two of them.
fn lists() -> Lists {
    let mut lists = Lists::default();
    lists.rename("Changes", "My 1 = work");
    lists.add("Fix");
    lists.add("文");
    lists.activate("文");
    lists.update(["a=b", "dir/two words", "z"].into_iter());
    lists.move_file("z", "", "Fix");
    let blocks = parse_blocks(b"@@ -1 +1 @@\n-a\n+b\n@@ -5,0 +6,2 @@\n+c\n+d\n");
    lists.move_blocks("a=b", "0123", &blocks, &[1], "Fix");
    lists
}

fn notes() -> Notes {
    let stars = [("refs/heads/a=b", true), ("refs/heads/main", false), ("refs/remotes/origin/文", true)];
    let stars = BTreeMap::from(stars.map(|(name, on)| (name.into(), on)));
    Notes { sign_off: true, stars, protected: Some("main;发布/*".into()), lists: lists() }
}

#[test]
fn keeps_all_notes() {
    assert_eq!(parse(&format(&notes())), notes());
    assert_eq!(parse(&format(&Notes::default())), Notes::default());
}

#[test]
fn an_empty_list_of_protected_branches_is_not_the_default() {
    assert_eq!(Notes::default().protected(), "main;master");
    let empty = Notes { protected: Some("".into()), ..Notes::default() };
    assert_eq!((parse(&format(&empty)).protected(), parse(&format(&empty))), ("", empty));
}

#[test]
fn ignores_damaged_lines() {
    assert_eq!(parse("star\n\0x=1\nstar=\nsign_off=true"), Notes { sign_off: true, ..Notes::default() });
}

#[test]
fn a_damaged_list_hides_no_change() {
    let text = format(&notes());
    assert!(text.contains("list=1 Fix\n"), "{text}");
    // The files of the missing list go to the default list, and the other ones stay where they are.
    let lists = parse(&text.replace("list=1 ", "list=x ")).lists;
    let of = |path| lists.lists_of(path).join("+");
    assert_eq!(["a=b", "dir/two words", "z"].map(of), ["My 1 = work+文", "文", "My 1 = work"]);
    // Without all its blocks, nobody knows the list of the other ones.
    for count in [1, 2] {
        let lists = parse(&text.replacen("block=", "block=x", count)).lists;
        assert_eq!((lists.is_split("a=b"), lists.lists_of("a=b")), (false, vec!["My 1 = work"]));
    }
}

#[test]
fn a_damaged_file_keeps_its_other_lines() {
    let repo = TestRepo::new();
    save(&repo.git, &notes()).unwrap();
    let path = repo.git.git_path("git-client-lite.txt");
    let bytes = [std::fs::read(&path).unwrap(), b"file=0 \xff\n".to_vec()].concat();
    std::fs::write(&path, bytes).unwrap();
    let loaded = load(&repo.git).unwrap();
    assert_eq!((loaded.sign_off, &loaded.stars), (true, &notes().stars));
    assert_eq!(loaded.lists.lists_of("z"), ["Fix"]);
    // Without the right to read it, the app cannot replace it.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(load(&repo.git).is_err());
}

#[test]
fn each_worktree_has_its_own_notes() {
    let repo = TestRepo::new();
    repo.write("a", "a\n");
    repo.commit_all("base");
    assert_eq!(load(&repo.git).unwrap(), Notes::default());
    let folder = tempfile::tempdir().unwrap();
    let other = folder.path().join("w");
    repo.sh(&["worktree", "add", "-q", other.to_str().unwrap()]);
    let other = Git::open(&other).unwrap();
    save(&repo.git, &notes()).unwrap();
    assert_eq!((load(&repo.git).unwrap(), load(&other).unwrap()), (notes(), Notes::default()));
    // A second save replaces the file.
    save(&repo.git, &Notes::default()).unwrap();
    assert_eq!(load(&repo.git).unwrap(), Notes::default());
    assert_eq!(repo.sh(&["status", "--short"]), "");
}
