use crate::common::TestRepo;
use git_client_lite::commit::*;
use git_client_lite::git::{Git, GitError};
use git_client_lite::status::{self, Entry, Kind};
use std::fs;

/// Commits the given paths, as if the user had checked every entry with that path.
fn commit_paths(git: &Git, paths: &[&str], amend: bool) -> Result<(), GitError> {
    let entries: Vec<Entry> =
        status::load(git).unwrap().entries.into_iter().filter(|e| paths.contains(&e.path.as_str())).collect();
    assert!(entries.len() >= paths.len(), "missing entries: {entries:?}");
    commit(git, &entries, "message", amend)
}

fn last_commit(repo: &TestRepo) -> String {
    repo.sh(&["show", "--name-status", "--format=", "-M", "HEAD"])
}

fn status_text(repo: &TestRepo) -> String {
    repo.sh(&["status", "--porcelain", "-uall"])
}

fn failing_hook(repo: &TestRepo) {
    repo.write(".git/hooks/pre-commit", "#!/bin/sh\necho hook says no >&2\nexit 1\n");
}

fn three_files() -> TestRepo {
    let repo = TestRepo::new();
    for name in ["a", "b", "c"] {
        repo.write(name, "one\n");
    }
    repo.commit_all("base");
    repo
}

#[test]
fn commits_only_checked_files() {
    let repo = three_files();
    repo.write("a", "two\n");
    repo.write("b", "two\n");
    repo.sh(&["add", "b"]);
    commit_paths(&repo.git, &["a"], false).unwrap();
    assert_eq!(last_commit(&repo), "M\ta");
    assert_eq!(status_text(&repo), "M  b");
}

#[test]
fn commits_the_content_on_disk() {
    let repo = three_files();
    repo.write("a", "staged\n");
    repo.sh(&["add", "a"]);
    repo.write("a", "on disk\n");
    commit_paths(&repo.git, &["a"], false).unwrap();
    assert_eq!(repo.sh(&["show", "HEAD:a"]), "on disk");
    assert_eq!(status_text(&repo), "");
}

#[test]
fn commits_unversioned_and_deleted() {
    let repo = three_files();
    repo.write("folder/new", "x");
    repo.write("other", "x");
    repo.delete("b");
    commit_paths(&repo.git, &["folder/new", "b"], false).unwrap();
    assert_eq!(last_commit(&repo), "D\tb\nA\tfolder/new");
    assert_eq!(status_text(&repo), "?? other");
}

#[test]
fn commits_a_staged_rename() {
    let repo = three_files();
    repo.write("r1", "a longer text\nfor the rename\n");
    repo.commit_all("r1");
    repo.sh(&["mv", "r1", "r2"]);
    commit_paths(&repo.git, &["r2"], false).unwrap();
    assert_eq!(last_commit(&repo), "R100\tr1\tr2");
    assert_eq!(status_text(&repo), "");
}

fn case_only_rename(repo: &TestRepo) {
    repo.write("Foo.txt", "a longer text\nfor the rename\n");
    repo.write("s", "one\n");
    repo.commit_all("foo");
    repo.sh(&["mv", "Foo.txt", "foo.txt"]);
    repo.write("s", "two\n");
    repo.sh(&["add", "s"]);
}

#[test]
fn commits_a_case_only_rename() {
    let repo = three_files();
    case_only_rename(&repo);
    repo.write("new", "x");
    commit_paths(&repo.git, &["foo.txt", "new"], false).unwrap();
    assert_eq!(last_commit(&repo), "R100\tFoo.txt\tfoo.txt\nA\tnew");
    assert_eq!(status_text(&repo), "M  s");
    assert!(!repo.git.git_path("lite-index").exists());
}

#[test]
fn case_only_rename_in_a_linked_worktree() {
    let repo = three_files();
    repo.write("Foo.txt", "a longer text\nfor the rename\n");
    repo.commit_all("foo");
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("linked");
    repo.sh(&["worktree", "add", "-q", path.to_str().unwrap()]);
    let git = Git::open(&path).unwrap();
    git.run(&["mv", "Foo.txt", "foo.txt"]).unwrap();
    commit_paths(&git, &["foo.txt"], false).unwrap();
    assert_eq!(repo.sh(&["show", "--name-status", "--format=", "-M", "linked"]), "R100\tFoo.txt\tfoo.txt");
    assert_eq!(status::load(&git).unwrap().entries, []);
}

#[test]
fn commits_removal_from_index() {
    let repo = three_files();
    repo.sh(&["rm", "-q", "--cached", "b"]);
    let entries: Vec<Entry> =
        status::load(&repo.git).unwrap().entries.into_iter().filter(|e| e.kind == Kind::Deleted).collect();
    commit(&repo.git, &entries, "message", false).unwrap();
    assert_eq!(last_commit(&repo), "D\tb");
    assert_eq!(status_text(&repo), "?? b");
}

#[test]
fn commits_both_entries_of_a_path() {
    let repo = three_files();
    repo.sh(&["rm", "-q", "--cached", "b"]);
    repo.write("b", "two\n");
    commit_paths(&repo.git, &["b"], false).unwrap();
    assert_eq!(last_commit(&repo), "M\tb");
    assert_eq!(status_text(&repo), "");
}

#[test]
fn first_commit_with_special_name() {
    let repo = TestRepo::new();
    repo.write("a.txt", "x");
    repo.write("b [1] 文.txt", "x");
    commit_paths(&repo.git, &["b [1] 文.txt"], false).unwrap();
    assert_eq!(last_commit(&repo), "A\tb [1] 文.txt");
    assert_eq!(status_text(&repo), "?? a.txt");
}

#[test]
fn failed_hook_restores_the_index() {
    let repo = three_files();
    failing_hook(&repo);
    repo.write("new", "x");
    repo.write("b", "two\n");
    repo.sh(&["add", "b"]);
    let before = status_text(&repo);
    let error = commit_paths(&repo.git, &["new"], false).unwrap_err();
    assert!(error.output.contains("hook says no"), "{error}");
    assert_eq!(status_text(&repo), before);
}

#[test]
fn failed_hook_with_temporary_index() {
    let repo = three_files();
    case_only_rename(&repo);
    failing_hook(&repo);
    let before = status_text(&repo);
    let error = commit_paths(&repo.git, &["foo.txt"], false).unwrap_err();
    assert!(error.output.contains("hook says no"), "{error}");
    assert_eq!(status_text(&repo), before);
    assert!(!repo.git.git_path("lite-index").exists());
}

#[test]
fn amend_message_only() {
    let repo = three_files();
    repo.write("b", "two\n");
    repo.sh(&["add", "b"]);
    let files = last_commit(&repo);
    commit(&repo.git, &[], "new subject", true).unwrap();
    assert_eq!(repo.sh(&["log", "--format=%s"]), "new subject");
    assert_eq!(last_commit(&repo), files);
    assert_eq!(status_text(&repo), "M  b");
}

#[test]
fn amend_with_a_file() {
    let repo = three_files();
    repo.write("new", "x");
    commit_paths(&repo.git, &["new"], true).unwrap();
    assert_eq!(repo.sh(&["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(last_commit(&repo), "A\ta\nA\tb\nA\tc\nA\tnew");
}

#[test]
fn message_keeps_hash_lines() {
    let repo = three_files();
    commit(&repo.git, &[], "a\n\n#12 fixed", true).unwrap();
    assert_eq!(last_message(&repo.git), "a\n\n#12 fixed");
}

#[test]
fn merge_commit() {
    let repo = TestRepo::conflict();
    assert!(has_conflict_markers(repo.read("a").as_bytes()));
    assert_eq!(merge_message(&repo.git), "Merge branch 'side'");
    repo.write("a", "both\n");
    assert!(!has_conflict_markers(repo.read("a").as_bytes()));
    mark_resolved(&repo.git, "a").unwrap();
    repo.write("a", "both, again\n");
    commit_merge(&repo.git, "merged").unwrap();
    assert_eq!(repo.sh(&["log", "-1", "--format=%s %p"]).split(' ').count(), 3);
    assert_eq!(repo.sh(&["show", "HEAD:a"]), "both, again");
}

#[test]
fn a_failed_merge_commit_and_an_abort_keep_other_changes() {
    let files = |a| [("a", a), ("x", "x\n")];
    let repo = TestRepo::merge_of(&files("base\n"), &files("main\n"), &files("side\n"));
    repo.write("x", "local\n");
    mark_resolved(&repo.git, "a").unwrap();
    failing_hook(&repo);
    assert!(commit_merge(&repo.git, "merged").is_err());
    git_client_lite::pick::abort(&repo.git, git_client_lite::status::Operation::Merge).unwrap();
    assert_eq!(repo.read("x"), "local\n");
}

#[test]
fn resolves_with_a_deleted_file() {
    let repo = TestRepo::conflict();
    repo.delete("a");
    mark_resolved(&repo.git, "a").unwrap();
    assert_eq!(status_text(&repo), "D  a");
}

#[test]
fn reverts() {
    let repo = three_files();
    repo.write("old", "a longer text\nfor the rename\n");
    repo.commit_all("old");
    repo.write("a", "two\n");
    repo.sh(&["add", "a"]);
    repo.delete("b");
    repo.write("new", "x");
    repo.sh(&["add", "new"]);
    repo.sh(&["mv", "old", "moved"]);
    for entry in status::load(&repo.git).unwrap().entries {
        revert(&repo.git, &entry).unwrap();
    }
    assert_eq!(status_text(&repo), "?? moved\n?? new");
    assert_eq!(repo.read("a").trim(), "one");
    assert_eq!(repo.read("new"), "x");
    assert!(fs::exists(repo.git.root().join("old")).unwrap());
}

#[test]
fn pushed_state() {
    let origin = three_files();
    assert!(!head_is_pushed(&origin.git));
    let repo = TestRepo::clone_of(origin.git.root());
    assert!(head_is_pushed(&repo.git));
    repo.write("a", "two\n");
    repo.commit_all("local");
    assert!(!head_is_pushed(&repo.git));
}

/// A file that Git no longer tracks, but that stays on disk and is ignored.
#[test]
fn stops_tracking_an_ignored_file() {
    let repo = three_files();
    repo.write(".gitignore", "b\n");
    repo.commit_all("ignore");
    repo.sh(&["rm", "-q", "--cached", "b"]);
    repo.write("b", "secret\n");
    commit_paths(&repo.git, &["b"], false).unwrap();
    assert_eq!(last_commit(&repo), "D\tb");
    assert_eq!(repo.read("b"), "secret\n");
}

#[test]
fn a_rename_does_not_commit_a_new_file_at_the_old_path() {
    let repo = three_files();
    repo.write("old", "a longer text\nfor the rename\n");
    repo.commit_all("old");
    repo.sh(&["mv", "old", "new"]);
    repo.write("old", "another file\n");
    commit_paths(&repo.git, &["new"], false).unwrap();
    assert_eq!(last_commit(&repo), "R100\told\tnew");
    assert_eq!(status_text(&repo), "?? old");
    assert_eq!(repo.read("old"), "another file\n");
}

#[test]
fn case_only_rename_with_other_content() {
    let repo = three_files();
    repo.write("Foo.txt", "a longer text\nfor the rename\n");
    repo.commit_all("foo");
    repo.sh(&["mv", "Foo.txt", "foo.txt"]);
    repo.write("foo.txt", "nothing in common\n");
    repo.sh(&["add", "foo.txt"]);
    commit_paths(&repo.git, &["Foo.txt", "foo.txt"], false).unwrap();
    assert_eq!(last_commit(&repo), "D\tFoo.txt\nA\tfoo.txt");
    assert_eq!(status_text(&repo), "");
}

#[test]
fn a_folder_replaces_a_file() {
    let repo = three_files();
    repo.delete("a");
    repo.write("a/inside", "x");
    commit_paths(&repo.git, &["a", "a/inside"], false).unwrap();
    assert_eq!(last_commit(&repo), "D\ta\nA\ta/inside");
    assert_eq!(status_text(&repo), "");
}

#[test]
fn revert_of_a_rename_keeps_a_new_file_at_the_old_path() {
    let repo = three_files();
    repo.write("old", "a longer text\nfor the rename\n");
    repo.commit_all("old");
    repo.sh(&["mv", "old", "new"]);
    repo.write("old", "another file\n");
    let entries = status::load(&repo.git).unwrap().entries;
    let rename = entries.iter().find(|entry| entry.path == "new").unwrap();
    let error = revert(&repo.git, rename).unwrap_err();
    assert!(error.output.contains("old"), "{error:?}");
    assert_eq!(repo.read("old"), "another file\n");
}

#[test]
fn reverts_a_case_only_rename() {
    let repo = three_files();
    case_only_rename(&repo);
    let entries = status::load(&repo.git).unwrap().entries;
    revert(&repo.git, entries.iter().find(|entry| entry.path == "foo.txt").unwrap()).unwrap();
    assert_eq!(status_text(&repo), "M  s");
}
