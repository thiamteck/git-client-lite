use crate::common::TestRepo;
use git_client_lite::branches::*;
use git_client_lite::git::Cancel;
use git_client_lite::status;
use std::path::PathBuf;

/// A bare remote with the branches `main` and `feature/x`, and one clone of it.
fn remote() -> (tempfile::TempDir, PathBuf, TestRepo) {
    let source = TestRepo::new();
    source.write("a", "one\n");
    source.commit_all("one");
    source.sh(&["branch", "feature/x"]);
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("remote.git");
    source.sh(&["clone", "-q", "--bare", ".", bare.to_str().unwrap()]);
    let clone = TestRepo::clone_of(&bare);
    (dir, bare, clone)
}

fn branch(name: &str, remote: Option<&str>, current: bool) -> Branch {
    Branch { name: name.into(), remote: remote.map(String::from), current }
}

#[test]
fn lists_local_and_remote() {
    let (_dir, _, repo) = remote();
    let expected =
        [branch("main", None, true), branch("feature/x", Some("origin"), false), branch("main", Some("origin"), false)];
    assert_eq!(list(&repo.git).unwrap(), expected);
    assert_eq!(expected[0].full_ref(), "refs/heads/main");
    assert_eq!(expected[1].full_ref(), "refs/remotes/origin/feature/x");
}

#[test]
fn switches_to_a_remote_branch() {
    let (_dir, _, repo) = remote();
    let target = branch("feature/x", Some("origin"), false);
    switch(&repo.git, &target).unwrap();
    let now = status::load(&repo.git).unwrap();
    assert_eq!((now.head.as_str(), now.upstream.as_deref()), ("feature/x", Some("origin/feature/x")));
    switch(&repo.git, &branch("main", None, false)).unwrap();
    switch(&repo.git, &target).unwrap();
    assert_eq!(status::load(&repo.git).unwrap().head, "feature/x");
}

#[test]
fn switch_keeps_local_changes() {
    let (_dir, _, repo) = remote();
    repo.sh(&["switch", "-q", "-c", "other"]);
    repo.write("a", "other\n");
    repo.commit_all("other");
    repo.write("a", "local\n");
    let error = switch(&repo.git, &branch("main", None, false)).unwrap_err();
    assert!(error.output.contains("overwritten"), "{error}");
    assert_eq!(repo.read("a"), "local\n");
}

#[test]
fn creates_a_branch() {
    let (_dir, _, repo) = remote();
    create(&repo.git, "x").unwrap();
    assert!(list(&repo.git).unwrap().contains(&branch("x", None, true)));
    assert!(create(&repo.git, "a b").is_err());
    assert!(create(&repo.git, "-d").is_err());
}

#[test]
fn push_sets_the_upstream() {
    let (_dir, _, repo) = remote();
    create(&repo.git, "new").unwrap();
    repo.write("b", "b");
    repo.commit_all("two");
    push(&repo.git, &Cancel::default()).unwrap();
    let now = status::load(&repo.git).unwrap();
    assert_eq!((now.upstream.as_deref(), now.ahead), (Some("origin/new"), 0));
    repo.write("b", "c");
    repo.commit_all("three");
    push(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(status::load(&repo.git).unwrap().ahead, 0);
}

#[test]
fn push_uses_the_only_remote() {
    let (_dir, _, repo) = remote();
    repo.sh(&["remote", "rename", "origin", "server"]);
    create(&repo.git, "new").unwrap();
    push(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(status::load(&repo.git).unwrap().upstream.as_deref(), Some("server/new"));
}

#[test]
fn push_without_a_remote() {
    let repo = TestRepo::new();
    repo.write("a", "a");
    repo.commit_all("one");
    let error = push(&repo.git, &Cancel::default()).unwrap_err();
    assert_eq!(error.output, "This repository has no remote.");
}

#[test]
fn push_from_a_detached_head() {
    let (_dir, _, repo) = remote();
    repo.sh(&["switch", "-q", "--detach"]);
    let error = push(&repo.git, &Cancel::default()).unwrap_err();
    assert_eq!(error.output, "Switch to a branch before you push.");
}

#[test]
fn pull_fast_forward_and_diverged() {
    let (_dir, bare, repo) = remote();
    repo.sh(&["config", "pull.rebase", "true"]);
    let other = TestRepo::clone_of(&bare);
    other.write("b", "b");
    other.commit_all("two");
    push(&other.git, &Cancel::default()).unwrap();
    // A local change in another file does not block a pull, also with pull.rebase=true.
    repo.write("a", "changed\n");
    pull(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(repo.read("b"), "b");

    other.write("b", "other");
    other.commit_all("three");
    push(&other.git, &Cancel::default()).unwrap();
    repo.write("a", "local");
    repo.commit_all("local");
    let head = repo.sh(&["rev-parse", "HEAD"]);
    fetch(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(status::load(&repo.git).unwrap().behind, 1);
    assert!(pull(&repo.git, &Cancel::default()).is_err());
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), head);
}

#[test]
fn cancel_does_not_stop_a_pull_that_writes_files() {
    let (_dir, bare, repo) = remote();
    let other = TestRepo::clone_of(&bare);
    other.write(".gitattributes", "*.slow filter=slow\n");
    other.write("x.slow", "x");
    other.commit_all("slow");
    push(&other.git, &Cancel::default()).unwrap();
    repo.sh(&["config", "filter.slow.smudge", "touch .git/started; sleep 2; cat"]);
    let (cancel, started) = (Cancel::default(), repo.git.root().join(".git/started"));
    let stop = cancel.clone();
    let thread = std::thread::spawn(move || {
        while !started.exists() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        stop.cancel();
    });
    let result = pull(&repo.git, &cancel);
    thread.join().unwrap();
    assert!(!repo.git.git_path("index.lock").exists());
    assert_eq!(repo.sh(&["status", "--porcelain"]), "");
    result.unwrap();
}
