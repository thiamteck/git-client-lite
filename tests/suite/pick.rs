use crate::common::TestRepo;
use git_client_lite::commit::{commit_operation, merge_message};
use git_client_lite::git::{Git, GitError};
use git_client_lite::merge::{Take, accept};
use git_client_lite::pick::*;
use git_client_lite::status::{Operation, load};
use std::collections::HashSet;

fn status_text(repo: &TestRepo) -> String {
    String::from_utf8(repo.git.run(&["status", "--porcelain"]).unwrap()).unwrap().replace('\n', ";")
}

#[test]
fn commits_a_solved_cherry_pick() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.sh(&["commit", "-q", "--amend", "--no-edit", "--author", "Ann <ann@example.invalid>"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.write("b", "open work\n");
    assert!(repo.git.run(&["cherry-pick", "side"]).is_err());
    assert_eq!(load(&repo.git).unwrap().operation_files, HashSet::from(["a".to_string()]));
    accept(&repo.git, "a", Take::Theirs).unwrap();
    repo.write("a", "edited after it was solved\n");
    commit_operation(&repo.git, &["a"], "picked", false).unwrap();
    assert_eq!(repo.sh(&["show", "HEAD:a"]), "edited after it was solved");
    assert_eq!(repo.sh(&["log", "-1", "--format=%an %cn %s"]), "Ann Test picked");
    assert_eq!(status_text(&repo), " M b;");
    assert_eq!(load(&repo.git).unwrap().operation, Operation::None);
}

#[test]
fn accept_yours_keeps_the_file_in_the_operation() {
    let repo = TestRepo::two_sides();
    assert!(repo.git.run(&["cherry-pick", "side"]).is_err());
    accept(&repo.git, "a", Take::Yours).unwrap();
    let status = load(&repo.git).unwrap();
    assert!(status.entries.is_empty() && status.operation_files.contains("a"));
    repo.write("a", "edited\n");
    commit_operation(&repo.git, &["a"], "picked", false).unwrap();
    assert_eq!(repo.sh(&["show", "HEAD:a"]), "edited");
}

#[test]
fn an_abort_keeps_other_work() {
    for (command, commit, operation) in
        [("cherry-pick", "side", Operation::CherryPick), ("revert", "main~1", Operation::Revert)]
    {
        let repo = TestRepo::two_sides();
        repo.write("a", "next\n");
        repo.commit_all("next");
        repo.write("b", "open work\n");
        repo.write("n", "new\n");
        let _ = repo.git.run(&[command, commit]);
        let status = load(&repo.git).unwrap();
        assert_eq!(status.operation, operation);
        assert!(status.has_conflicts() && status.operation_files.contains("a"));
        abort(&repo.git, operation).unwrap();
        assert_eq!([repo.read("a"), repo.read("b"), repo.read("n")], ["next\n", "open work\n", "new\n"]);
        assert_eq!(status_text(&repo), " M b;?? n;");
    }
}

type Action = fn(&Git, &str) -> Result<Outcome, GitError>;

fn head(repo: &TestRepo) -> String {
    repo.sh(&["rev-parse", "HEAD"])
}

fn side(repo: &TestRepo) -> String {
    repo.sh(&["rev-parse", "side"])
}

/// Adds a commit with the new file `c` to `side`.
fn side_adds_a_file(repo: &TestRepo) {
    repo.sh(&["switch", "-q", "side"]);
    repo.write("c", "c\n");
    repo.commit_all("add c");
    repo.sh(&["switch", "-q", "main"]);
}

#[test]
fn a_new_file_stays_new_after_a_cherry_pick() {
    let repo = TestRepo::two_sides();
    side_adds_a_file(&repo);
    repo.write("new", "new\n");
    repo.sh(&["add", "new"]);
    assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Done);
    assert_eq!(repo.sh(&["log", "-1", "--format=%s"]), "add c");
    assert_eq!(repo.sh(&["show", "--format=", "--name-only", "HEAD"]), "c");
    assert_eq!(status_text(&repo), " A new;");
}

#[test]
fn a_renamed_file_stays_renamed() {
    let repo = TestRepo::two_sides();
    side_adds_a_file(&repo);
    repo.sh(&["mv", "b", "moved"]);
    assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Done);
    assert_eq!(status_text(&repo), " R b -> moved;");
}

#[test]
fn a_partly_staged_file_stops_the_action() {
    let repo = TestRepo::two_sides();
    side_adds_a_file(&repo);
    repo.write("b", "staged\n");
    repo.sh(&["add", "b"]);
    repo.write("b", "on disk\n");
    for result in [cherry_pick(&repo.git, &side(&repo)), revert(&repo.git, &head(&repo))] {
        assert!(result.unwrap_err().output.ends_with(":\nb"));
        assert_eq!([repo.sh(&["show", ":b"]), repo.read("b")], ["staged", "on disk\n"]);
    }
}

#[test]
fn stops_with_conflicts() {
    let actions: [(Action, &str); 2] = [(cherry_pick, "side"), (revert, "main~1")];
    for (action, commit) in actions {
        let repo = TestRepo::two_sides();
        repo.write("a", "next\n");
        repo.commit_all("next");
        repo.write("new", "new\n");
        repo.sh(&["add", "new"]);
        assert_eq!(action(&repo.git, &repo.sh(&["rev-parse", commit])).unwrap(), Outcome::Conflicts);
        assert_eq!(repo.read("new"), "new\n");
        assert!(action(&repo.git, &side(&repo)).is_err());
        abort(&repo.git, load(&repo.git).unwrap().operation).unwrap();
        assert_eq!([repo.read("a"), repo.read("new")], ["next\n", "new\n"]);
    }
}

#[test]
fn nothing_to_do() {
    let repo = TestRepo::two_sides();
    side_adds_a_file(&repo);
    let commit = side(&repo);
    repo.write("b", "open work\n");
    for action in [cherry_pick, revert] {
        assert_eq!(action(&repo.git, &commit).unwrap(), Outcome::Done);
        let before = head(&repo);
        assert_eq!(action(&repo.git, &commit).unwrap(), Outcome::Nothing);
        assert_eq!(head(&repo), before);
        assert!(!load(&repo.git).unwrap().is_open());
        assert_eq!(status_text(&repo), " M b;");
    }
}

#[test]
fn a_refused_action_keeps_the_new_files() {
    let repo = TestRepo::two_sides();
    repo.write("a", "open work\n");
    repo.write("new", "new\n");
    repo.sh(&["add", "new"]);
    let error = cherry_pick(&repo.git, &side(&repo)).unwrap_err();
    assert_eq!(error.output, "These files have open changes:\na");
    assert_eq!(repo.read("a"), "open work\n");
    assert_eq!(status_text(&repo), " M a;A  new;");
}

fn failing_hook(repo: &TestRepo, name: &str) {
    repo.write(&format!(".git/hooks/{name}"), "#!/bin/sh\necho hook says no >&2\nexit 1\n");
}

#[test]
fn a_failing_hook_keeps_the_operation_open() {
    let repo = TestRepo::two_sides();
    assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Conflicts);
    accept(&repo.git, "a", Take::Theirs).unwrap();
    failing_hook(&repo, "commit-msg");
    let error = commit_operation(&repo.git, &["a"], "picked", false).unwrap_err();
    assert!(error.output.contains("hook says no"));
    assert_eq!(load(&repo.git).unwrap().operation, Operation::CherryPick);
}

#[test]
fn a_hook_can_stop_the_new_commit() {
    let repo = TestRepo::two_sides();
    side_adds_a_file(&repo);
    // Git does not run `commit-msg` for a cherry-pick without conflicts.
    failing_hook(&repo, "prepare-commit-msg");
    let before = head(&repo);
    let error = cherry_pick(&repo.git, &side(&repo)).unwrap_err();
    assert!(error.output.contains("hook says no"), "{error}");
    assert_eq!(head(&repo), before);
    let status = load(&repo.git).unwrap();
    assert!(status.operation == Operation::CherryPick && status.operation_files.contains("c"));
}

#[test]
fn a_hook_can_stop_a_revert() {
    let repo = TestRepo::two_sides();
    failing_hook(&repo, "prepare-commit-msg");
    let before = head(&repo);
    let error = revert(&repo.git, &before).unwrap_err();
    assert!(error.output.contains("hook says no"), "{error}");
    assert_eq!(head(&repo), before);
}

#[test]
fn a_known_solution_waits_for_the_commit() {
    let repo = TestRepo::two_sides();
    for name in ["rerere.enabled", "rerere.autoUpdate"] {
        repo.sh(&["config", name, "true"]);
    }
    let before = head(&repo);
    assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Conflicts);
    repo.write("a", "solved\n");
    commit_operation(&repo.git, &["a"], "picked", false).unwrap();
    repo.sh(&["reset", "-q", "--hard", &before]);
    // Git now solves the conflict without help, but it does not commit.
    assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Conflicts);
    assert_eq!(repo.read("a"), "solved\n");
    let status = load(&repo.git).unwrap();
    assert!(status.operation == Operation::CherryPick && !status.has_conflicts());
}

#[test]
fn undoes_the_last_commit() {
    let repo = TestRepo::two_sides();
    let before = head(&repo);
    repo.write("a", "changed\n");
    repo.write("n", "new\n");
    repo.delete("b");
    repo.commit_all("subject\n\nsecond paragraph");
    assert_eq!(undo(&repo.git, &head(&repo)).unwrap(), "subject\n\nsecond paragraph");
    assert_eq!(head(&repo), before);
    assert_eq!(status_text(&repo), "M  a;D  b;A  n;");
}

#[test]
fn does_not_undo_a_pushed_commit() {
    let repo = TestRepo::two_sides();
    let commit = head(&repo);
    repo.sh(&["update-ref", "refs/remotes/origin/other", &commit]);
    assert!(undo(&repo.git, &commit).unwrap_err().output.contains("Use Revert Commit"));
    assert_eq!(head(&repo), commit);
}

#[test]
fn does_not_undo_another_commit() {
    let repo = TestRepo::two_sides();
    let commit = head(&repo);
    assert!(undo(&repo.git, &side(&repo)).is_err());
    assert_eq!(head(&repo), commit);
}

#[test]
fn undo_on_a_detached_head() {
    let repo = TestRepo::two_sides();
    let (main, parent) = (head(&repo), repo.sh(&["rev-parse", "HEAD^"]));
    repo.sh(&["switch", "-q", "--detach"]);
    undo(&repo.git, &main).unwrap();
    assert_eq!([head(&repo), repo.sh(&["rev-parse", "main"])], [parent, main]);
    assert!(load(&repo.git).unwrap().detached);
}

#[test]
fn commits_a_solved_revert_with_a_deleted_file() {
    let repo = TestRepo::two_sides();
    repo.write("a", "next\n");
    repo.write("n", "new\n");
    repo.commit_all("next");
    let commit = head(&repo);
    repo.write("a", "last\n");
    repo.commit_all("last");
    assert_eq!(revert(&repo.git, &commit).unwrap(), Outcome::Conflicts);
    accept(&repo.git, "a", Take::Theirs).unwrap();
    repo.write("other", "unversioned\n");
    commit_operation(&repo.git, &["a", "n"], "reverted", false).unwrap();
    assert_eq!(repo.sh(&["show", "--format=", "--name-status", "HEAD"]), "M\ta\nD\tn");
    assert_eq!(status_text(&repo), "?? other;");
}

#[test]
fn commits_only_a_deletion() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.delete("a");
    repo.commit_all("delete a");
    repo.sh(&["switch", "-q", "main"]);
    repo.write("b", "open work\n");
    repo.write("other", "unversioned\n");
    assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Conflicts);
    accept(&repo.git, "a", Take::Theirs).unwrap();
    commit_operation(&repo.git, &["a"], "picked", false).unwrap();
    assert_eq!(repo.sh(&["show", "--format=", "--name-status", "HEAD"]), "D\ta");
    assert_eq!(status_text(&repo), " M b;?? other;");
}

#[test]
fn does_not_replace_a_new_file_that_git_ignores() {
    let repo = TestRepo::two_sides();
    side_adds_a_file(&repo);
    repo.write(".gitignore", "c\n");
    repo.commit_all("ignore c");
    repo.write("c", "my work\n");
    repo.sh(&["add", "-f", "c"]);
    let error = cherry_pick(&repo.git, &side(&repo)).unwrap_err();
    assert_eq!(error.output.lines().last(), Some("c"));
    assert_eq!(repo.read("c"), "my work\n");
}

#[test]
fn an_open_file_of_the_commit_stops_the_action() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.write("a", "side 2\n");
    repo.write("b", "same on both\n");
    repo.commit_all("side 2");
    repo.sh(&["switch", "-q", "main"]);
    repo.write("b", "same on both\n");
    repo.commit_all("same b");
    repo.write("b", "open work\n");
    // Git alone starts here, because `b` needs no change. The commit of the conflict then contains the open work.
    let error = cherry_pick(&repo.git, &side(&repo)).unwrap_err();
    assert_eq!(error.output.lines().last(), Some("b"));
    assert!(!load(&repo.git).unwrap().is_open());
    assert_eq!(repo.read("b"), "open work\n");
}

#[test]
fn a_message_can_start_with_a_number_sign() {
    for cleanup in ["default", "scissors"] {
        let repo = TestRepo::two_sides();
        repo.sh(&["config", "commit.cleanup", cleanup]);
        repo.sh(&["switch", "-q", "side"]);
        repo.sh(&["commit", "-q", "--amend", "--cleanup=whitespace", "-m", "#42: fix\n\n# Conflicts: none\nend"]);
        repo.sh(&["switch", "-q", "main"]);
        assert_eq!(cherry_pick(&repo.git, &side(&repo)).unwrap(), Outcome::Conflicts);
        assert_eq!(merge_message(&repo.git), "#42: fix\n\n# Conflicts: none\nend");
    }
}
