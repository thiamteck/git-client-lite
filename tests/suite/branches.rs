use crate::common::TestRepo;
use crate::push::push_now as push;
use git_client_lite::branches::*;
use git_client_lite::commit::merge_message;
use git_client_lite::git::Cancel;
use git_client_lite::pick::abort;
use git_client_lite::status::{self, Operation};
use std::path::PathBuf;

/// A bare remote with the branches `main` and `feature/x`, and one clone of it.
pub fn remote() -> (tempfile::TempDir, PathBuf, TestRepo) {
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
    Branch { name: name.into(), remote: remote.map(String::from), current, favorite: false, worktree: None }
}

#[test]
fn favorites_come_first() {
    let order = |stars: &[(&str, bool)]| {
        let (local, origin) = (["a", "main", "z"], ["b", "master"]);
        let mut branches: Vec<_> = local.map(|name| branch(name, None, false)).into();
        branches.extend(origin.map(|name| branch(name, Some("origin"), false)));
        let stars = stars.iter().map(|(name, on)| (name.to_string(), *on)).collect();
        mark_favorites(&mut branches, &stars);
        let text = |branch: Branch| format!("{}{}", branch.name, if branch.favorite { "*" } else { "" });
        branches.into_iter().map(text).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(order(&[]), "main* a z master* b");
    assert_eq!(order(&[("refs/heads/z", true), ("refs/heads/main", false)]), "z* a main master* b");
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
    create(&repo.git, "x", None).unwrap();
    assert!(list(&repo.git).unwrap().contains(&branch("x", None, true)));
    assert!(create(&repo.git, "a b", None).is_err());
    assert!(create(&repo.git, "-d", None).is_err());
}

#[test]
fn push_sets_the_upstream() {
    let (_dir, _, repo) = remote();
    create(&repo.git, "new", None).unwrap();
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
    create(&repo.git, "new", None).unwrap();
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
    merge_remote(&repo.git, "@{upstream}").unwrap();
    assert_eq!(repo.sh(&["log", "-1", "--format=%s"]), "Merge remote-tracking branch 'origin/main'");
    assert_eq!((repo.read("a"), repo.read("b")), ("local".into(), "other".into()));
}

/// A branch `side` and the current branch `main` that both have new commits, but no conflict.
fn two_branches() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "a\n");
    repo.commit_all("base");
    repo.sh(&["switch", "-q", "-c", "side"]);
    repo.write("b", "b\n");
    repo.commit_all("side");
    repo.sh(&["switch", "-q", "main"]);
    repo.write("c", "c\n");
    repo.commit_all("main");
    repo
}

#[test]
fn merges_a_branch() {
    let repo = two_branches();
    // A tag with the same name must not win.
    repo.sh(&["tag", "side", "main"]);
    merge(&repo.git, &branch("side", None, false)).unwrap();
    assert_eq!(repo.read("b"), "b\n");
    assert_eq!(repo.sh(&["log", "-1", "--format=%s"]), "Merge branch 'side'");
}

#[test]
fn a_merge_with_conflicts_is_not_an_error() {
    let repo = TestRepo::conflict();
    let side = branch("side", None, false);
    // The merge of `conflict()` is still open, so Git refuses a second one.
    assert!(merge(&repo.git, &side).unwrap_err().output.contains("unmerged files"));
    abort(&repo.git, Operation::Merge).unwrap();
    merge(&repo.git, &side).unwrap();
    assert_eq!(merge_message(&repo.git), "Merge branch 'side'");
    assert_eq!(status::load(&repo.git).unwrap().operation, Operation::Merge);
}

#[test]
fn tells_that_git_stashed_other_changes() {
    let files = |a| [("a", a), ("x", "x\n")];
    let repo = TestRepo::merge_of(&files("base\n"), &files("main\n"), &files("side\n"));
    assert!(!status::load(&repo.git).unwrap().stashed);
    abort(&repo.git, Operation::Merge).unwrap();
    repo.sh(&["config", "merge.autoStash", "true"]);
    repo.write("x", "local\n");
    merge(&repo.git, &branch("side", None, false)).unwrap();
    assert!(status::load(&repo.git).unwrap().stashed);
    abort(&repo.git, Operation::Merge).unwrap();
    assert_eq!(repo.read("x"), "local\n");
    assert!(!status::load(&repo.git).unwrap().stashed);
}

#[test]
fn shows_why_git_refuses_a_merge() {
    let repo = TestRepo::conflict();
    abort(&repo.git, Operation::Merge).unwrap();
    repo.write("a", "local\n");
    let error = merge(&repo.git, &branch("side", None, false)).unwrap_err();
    assert!(error.output.contains("would be overwritten by merge"), "{error}");
    assert_eq!(repo.read("a"), "local\n");
}

#[test]
fn shows_the_output_of_a_failed_merge_hook() {
    let repo = two_branches();
    repo.write(".git/hooks/pre-merge-commit", "#!/bin/sh\necho 'hook says no' >&2\nexit 1\n");
    let error = merge(&repo.git, &branch("side", None, false)).unwrap_err();
    assert!(error.output.contains("hook says no"), "{error}");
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

#[test]
fn notices_another_branch_or_commit() {
    let repo = two_branches();
    let seen = place(&repo.git).unwrap();
    check_place(&repo.git, &seen).unwrap();
    // The new branch has the same commit.
    create(&repo.git, "x", None).unwrap();
    assert!(check_place(&repo.git, &seen).is_err());
    repo.sh(&["switch", "-q", "main"]);
    check_place(&repo.git, &seen).unwrap();
    repo.write("new", "new");
    repo.commit_all("new");
    assert!(check_place(&repo.git, &seen).is_err());
}

#[test]
fn knows_a_merged_branch() {
    let repo = two_branches();
    let side = branch("side", None, false);
    assert!(!is_merged(&repo.git, &side));
    merge(&repo.git, &side).unwrap();
    assert!(is_merged(&repo.git, &side));
}

#[test]
fn creates_a_branch_at_an_old_commit() {
    let repo = two_branches();
    let first = repo.sh(&["rev-list", "--max-parents=0", "HEAD"]);
    create(&repo.git, "old", Some(&first)).unwrap();
    assert_eq!(repo.sh(&["branch", "--show-current"]), "old");
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), first);
}

#[test]
fn a_branch_from_a_remote_branch_has_no_upstream() {
    let (_dir, _, repo) = remote();
    create(&repo.git, "mine", Some("refs/remotes/origin/main")).unwrap();
    assert!(repo.git.run(&["rev-parse", "--verify", "--quiet", "@{upstream}"]).is_err());
}

#[test]
fn a_renamed_branch_goes_to_its_old_remote() {
    let (_dir, path, repo) = remote();
    repo.sh(&["remote", "add", "fork", path.to_str().unwrap()]);
    create(&repo.git, "f", None).unwrap();
    repo.sh(&["push", "-q", "-u", "fork", "f"]);
    rename(&repo.git, "f", "feature/g").unwrap();
    assert_eq!(push_remote(&repo.git).unwrap(), "fork");
    push(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "--abbrev-ref", "@{upstream}"]), "fork/feature/g");
}

#[test]
fn renames_only_upper_and_lower_case() {
    let repo = two_branches();
    create(&repo.git, "new", None).unwrap();
    rename(&repo.git, "new", "New").unwrap();
    assert_eq!(repo.sh(&["branch", "--show-current"]), "New");
}

#[test]
fn a_rename_does_not_replace_a_branch() {
    let repo = two_branches();
    create(&repo.git, "x", None).unwrap();
    assert!(rename(&repo.git, "x", "main").is_err());
}

#[test]
fn counts_commits_that_only_a_branch_has() {
    let (_dir, _, repo) = remote();
    create(&repo.git, "f", None).unwrap();
    assert_eq!(unmerged(&repo.git, "f").unwrap(), 0);
    for text in ["1", "2"] {
        repo.write("f", text);
        repo.commit_all(text);
    }
    repo.sh(&["switch", "-q", "main"]);
    assert_eq!(unmerged(&repo.git, "f").unwrap(), 2);
    repo.sh(&["push", "-q", "-u", "origin", "f"]);
    assert_eq!(unmerged(&repo.git, "f").unwrap(), 0);
}

#[test]
fn deletes_a_branch_with_the_name_of_a_tag() {
    let repo = two_branches();
    repo.sh(&["branch", "v1", "side"]);
    repo.sh(&["tag", "v1", "main"]);
    assert_eq!(unmerged(&repo.git, "v1").unwrap(), 1);
    delete(&repo.git, "v1", unmerged(&repo.git, "v1").unwrap()).unwrap();
    assert_eq!(repo.sh(&["for-each-ref", "--format=%(refname)"]), "refs/heads/main\nrefs/heads/side\nrefs/tags/v1");
}

#[test]
fn a_local_upstream_is_no_remote() {
    let (_dir, _, repo) = remote();
    repo.sh(&["config", "branch.main.remote", "."]);
    assert_eq!(push_remote(&repo.git).unwrap(), "origin");
}

#[test]
fn finds_the_current_branch_with_other_letters() {
    let repo = two_branches();
    repo.sh(&["branch", "feature/z"]);
    repo.sh(&["switch", "-q", "-c", "Feature/y"]);
    let current: Vec<_> = list(&repo.git).unwrap().into_iter().filter(|branch| branch.current).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].name.to_lowercase(), "feature/y");
}

#[test]
fn a_folder_has_one_spelling() {
    let repo = two_branches();
    repo.sh(&["branch", "feature/z"]);
    repo.sh(&["branch", "feature/x"]);
    for result in [create(&repo.git, "Feature/y", None), rename(&repo.git, "feature/x", "Feature/x")] {
        assert!(result.unwrap_err().output.contains("feature/"));
    }
    assert_eq!(repo.sh(&["branch", "--show-current"]), "main");
    create(&repo.git, "feature/y", None).unwrap();
    rename(&repo.git, "feature/y", "feature/Y").unwrap();
}

#[test]
fn a_rename_to_the_same_name_keeps_the_upstream() {
    let (_dir, _path, repo) = remote();
    push(&repo.git, &Cancel::default()).unwrap();
    rename(&repo.git, "main", "main").unwrap();
    assert_eq!(repo.sh(&["rev-parse", "--abbrev-ref", "main@{upstream}"]), "origin/main");
}

#[test]
fn does_not_delete_a_commit_that_came_after_the_question() {
    let repo = two_branches();
    repo.sh(&["branch", "f"]);
    let count = unmerged(&repo.git, "f").unwrap();
    let tree = repo.sh(&["rev-parse", "f^{tree}"]);
    let commit = repo.sh(&["commit-tree", "-p", "f", "-m", "later", &tree]);
    repo.sh(&["update-ref", "refs/heads/f", &commit]);
    assert!(delete(&repo.git, "f", count).is_err());
    assert_eq!(repo.sh(&["rev-parse", "f"]), commit);
    delete(&repo.git, "f", count + 1).unwrap();
}
