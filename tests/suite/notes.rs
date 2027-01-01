use crate::common::TestRepo;
use git_client_lite::git::Git;
use git_client_lite::notes::{Notes, format, load, parse, save};
use std::collections::BTreeMap;

fn notes() -> Notes {
    let stars = [("refs/heads/a=b", true), ("refs/heads/main", false), ("refs/remotes/origin/文", true)];
    Notes { sign_off: true, stars: BTreeMap::from(stars.map(|(name, on)| (name.into(), on))) }
}

#[test]
fn keeps_all_notes() {
    assert_eq!(parse(&format(&notes())), notes());
    assert_eq!(parse(&format(&Notes::default())), Notes::default());
}

#[test]
fn ignores_damaged_lines() {
    assert_eq!(parse("star\n\0x=1\nstar=\nsign_off=true"), Notes { sign_off: true, ..Notes::default() });
}

#[test]
fn each_worktree_has_its_own_notes() {
    let repo = TestRepo::new();
    repo.write("a", "a\n");
    repo.commit_all("base");
    assert_eq!(load(&repo.git), Notes::default());
    let folder = tempfile::tempdir().unwrap();
    let other = folder.path().join("w");
    repo.sh(&["worktree", "add", "-q", other.to_str().unwrap()]);
    let other = Git::open(&other).unwrap();
    save(&repo.git, &notes()).unwrap();
    assert_eq!((load(&repo.git), load(&other)), (notes(), Notes::default()));
    // A second save replaces the file.
    save(&repo.git, &Notes::default()).unwrap();
    assert_eq!(load(&repo.git), Notes::default());
    assert_eq!(repo.sh(&["status", "--short"]), "");
}
