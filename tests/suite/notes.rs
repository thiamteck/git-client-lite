use crate::common::TestRepo;
use git_client_lite::diff::parse_blocks;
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

fn with_commit() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "a\n");
    repo.commit_all("base");
    repo
}

#[test]
fn worktrees_share_values() {
    let repo = with_commit();
    let other = repo.worktree("other");
    save(&repo.git, &notes()).unwrap();
    assert_eq!(load(&repo.git).unwrap(), notes());
    // Each worktree has its own changes, so the lists are not shared.
    assert_eq!(load(&other.git).unwrap(), Notes { lists: Lists::default(), ..notes() });

    let mut lists = Lists::default();
    lists.add("Only here");
    let changed = Notes { lists, protected: Some("dev".into()), ..Notes::default() };
    save(&other.git, &changed).unwrap();
    assert_eq!(load(&other.git).unwrap(), changed);
    assert_eq!(load(&repo.git).unwrap(), Notes { lists: notes().lists, ..changed });
    save(&repo.git, &Notes::default()).unwrap();
    assert_eq!(load(&repo.git).unwrap(), Notes::default());
    assert_eq!(repo.sh(&["status", "--short"]), "");
}

#[test]
fn values_of_an_older_version() {
    let repo = with_commit();
    let other = repo.worktree("other");
    let (own, shared) = (other.git.git_path("git-client-lite.txt"), repo.git.git_path("git-client-lite.txt"));
    std::fs::write(&own, format(&notes())).unwrap();
    assert_eq!(load(&other.git).unwrap(), notes());
    std::fs::write(&shared, "sign_off=false\nno_star=refs/heads/a=b\nprotected=\n").unwrap();
    let loaded = load(&other.git).unwrap();
    assert_eq!((loaded.sign_off, loaded.protected()), (false, ""));
    assert_eq!((loaded.stars["refs/heads/a=b"], loaded.stars["refs/remotes/origin/文"]), (false, true));
    // The first save moves the values.
    std::fs::remove_file(&shared).unwrap();
    save(&other.git, &notes()).unwrap();
    assert_eq!(parse(&std::fs::read_to_string(&own).unwrap()), Notes { lists: lists(), ..Notes::default() });
    save(&other.git, &Notes { sign_off: false, ..notes() }).unwrap();
    assert!(!load(&other.git).unwrap().sign_off);
}

#[test]
fn a_damaged_shared_file_stops_a_save() {
    let repo = with_commit();
    let other = repo.worktree("other");
    std::fs::create_dir(repo.git.git_path("git-client-lite.txt")).unwrap();
    assert!(load(&other.git).is_err());
    assert!(save(&other.git, &notes()).is_err());
    assert!(!other.git.git_path("git-client-lite.txt").exists());
}
