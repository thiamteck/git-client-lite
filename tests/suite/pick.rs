use crate::common::TestRepo;
use git_client_lite::commit::commit_operation;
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
    commit_operation(&repo.git, &["a"], "picked").unwrap();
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
    commit_operation(&repo.git, &["a"], "picked").unwrap();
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
