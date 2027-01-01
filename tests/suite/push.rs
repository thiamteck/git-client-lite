use crate::branches::remote;
use crate::common::TestRepo;
use git_client_lite::branches::{create, fetch, merge_remote};
use git_client_lite::git::{Cancel, Git, GitError};
use git_client_lite::notes::{self, Notes};
use git_client_lite::push::*;

/// Pushes the current branch without a look at the commits.
pub fn push_now(git: &Git, cancel: &Cancel) -> Result<(), GitError> {
    push(git, &outgoing(git)?, false, cancel)
}

fn commit(repo: &TestRepo, file: &str, message: &str) {
    repo.write(file, message);
    repo.commit_all(message);
}

fn subjects(commits: &[git_client_lite::log::Commit]) -> Vec<&str> {
    commits.iter().map(|commit| commit.subject.as_str()).collect()
}

#[test]
fn lists_the_commits_of_a_push() {
    let (_dir, _, repo) = remote();
    assert!(outgoing(&repo.git).unwrap().commits.is_empty());
    commit(&repo, "b", "two");
    commit(&repo, "b", "three");
    let main = outgoing(&repo.git).unwrap();
    assert_eq!(subjects(&main.commits), ["three", "two"]);
    assert_eq!((main.label().as_str(), main.known.is_some(), main.removed.len()), ("main → origin/main", true, 0));

    create(&repo.git, "new", None).unwrap();
    commit(&repo, "b", "four");
    let new = outgoing(&repo.git).unwrap();
    // The remote does not have the two commits of `main` yet.
    assert_eq!(subjects(&new.commits), ["four", "three", "two"]);
    assert_eq!((new.label().as_str(), new.known), ("new → origin/new (new branch)", None));
}

#[test]
fn a_new_branch_can_go_out_without_a_commit() {
    let (_dir, _, repo) = remote();
    create(&repo.git, "new", None).unwrap();
    assert!(outgoing(&repo.git).unwrap().commits.is_empty());
    push_now(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "--abbrev-ref", "@{upstream}"]), "origin/new");
}

#[test]
fn a_repository_without_a_commit_has_nothing_to_push() {
    let repo = TestRepo::new();
    repo.sh(&["remote", "add", "origin", "nowhere"]);
    assert_eq!(outgoing(&repo.git).unwrap_err().output, "This branch has no commit yet.");
}

#[test]
fn a_force_push_replaces_only_the_commits_that_the_user_saw() {
    let (_dir, bare, repo) = remote();
    repo.sh(&["switch", "-q", "feature/x"]);
    commit(&repo, "b", "old text");
    push_now(&repo.git, &Cancel::default()).unwrap();
    repo.sh(&["commit", "-q", "--amend", "-m", "new text"]);
    let seen = outgoing(&repo.git).unwrap();
    assert_eq!((subjects(&seen.commits), subjects(&seen.removed)), (vec!["new text"], vec!["old text"]));
    assert!(!seen.protected);
    let error = push(&repo.git, &seen, false, &Cancel::default()).unwrap_err();
    assert!(is_rejected(&error), "{error}");

    // Another person pushes, and the app fetches that commit after the window opened.
    let other = TestRepo::clone_of(&bare);
    other.sh(&["switch", "-q", "feature/x"]);
    commit(&other, "c", "other person");
    push_now(&other.git, &Cancel::default()).unwrap();
    fetch(&repo.git, &Cancel::default()).unwrap();
    let error = push(&repo.git, &seen, true, &Cancel::default()).unwrap_err();
    assert!(error.output.contains("stale info") && !is_rejected(&error), "{error}");
    assert_eq!(other.sh(&["ls-remote", "origin", "refs/heads/feature/x"])[..40], other.sh(&["rev-parse", "HEAD"]));

    push(&repo.git, &outgoing(&repo.git).unwrap(), true, &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["ls-remote", "origin", "refs/heads/feature/x"])[..40], repo.sh(&["rev-parse", "HEAD"]));
}

#[test]
fn main_and_master_are_protected() {
    let (_dir, _, repo) = remote();
    assert!(outgoing(&repo.git).unwrap().protected);
    create(&repo.git, "master", None).unwrap();
    assert!(outgoing(&repo.git).unwrap().protected);
    create(&repo.git, "x/main", None).unwrap();
    assert!(!outgoing(&repo.git).unwrap().protected);
}

#[test]
fn names_of_protected_branches() {
    let all =
        |names: &[&str], patterns: &str| names.iter().map(|name| is_protected(name, patterns)).collect::<Vec<_>>();
    let patterns = "main; release/* ;*-live";
    assert_eq!(all(&["main", "MAIN", "release/1/2", "eu-live"], patterns), [true; 4]);
    assert_eq!(all(&["main2", "release", "feature/main", "-liver"], patterns), [false; 4]);
    assert_eq!(all(&["abc", "aXbYc", "acb", "ac"], "a*b*c"), [true, true, false, false]);
    // One letter cannot be the start and the end.
    assert_eq!(all(&["a", "aa", "aba"], "a*a"), [false, true, true]);
    assert_eq!([all(&["main", ""], ""), all(&["main", ""], ";;")], [[false; 2]; 2]);
}

#[test]
fn the_user_chooses_the_protected_branches() {
    let (_dir, _, repo) = remote();
    notes::save(&repo.git, &Notes { protected: Some("dev/*".into()), ..Notes::default() }).unwrap();
    assert!(!outgoing(&repo.git).unwrap().protected);
    create(&repo.git, "dev/1", None).unwrap();
    assert!(outgoing(&repo.git).unwrap().protected);
}

#[test]
fn a_worktree_protects_the_same_branches() {
    let (_dir, _, repo) = remote();
    let other = repo.worktree("dev");
    assert!(!outgoing(&other.git).unwrap().protected);
    notes::save(&repo.git, &Notes { protected: Some("dev".into()), ..Notes::default() }).unwrap();
    assert!(outgoing(&other.git).unwrap().protected);
}

#[test]
fn a_list_that_the_app_cannot_read_stops_the_push() {
    let (_dir, _, repo) = remote();
    std::fs::create_dir(repo.git.git_path("git-client-lite.txt")).unwrap();
    assert!(outgoing(&repo.git).is_err());
}

#[test]
fn a_new_commit_of_another_person_is_a_rejection() {
    let (_dir, bare, repo) = remote();
    let other = TestRepo::clone_of(&bare);
    commit(&other, "c", "other person");
    push_now(&other.git, &Cancel::default()).unwrap();
    commit(&repo, "b", "mine");
    // This repository does not know the new commit yet.
    let error = push_now(&repo.git, &Cancel::default()).unwrap_err();
    assert!(is_rejected(&error), "{error}");
}

#[test]
fn pushes_again_to_the_same_target() {
    let (_dir, bare, repo) = remote();
    let other = TestRepo::clone_of(&bare);
    commit(&other, "c", "other person");
    push_now(&other.git, &Cancel::default()).unwrap();
    commit(&repo, "b", "mine");
    let seen = outgoing(&repo.git).unwrap();
    fetch(&repo.git, &Cancel::default()).unwrap();
    merge_remote(&repo.git, &seen.tracking()).unwrap();
    repo.sh(&["branch", "-q", "copy"]);
    repo.sh(&["switch", "-q", "copy"]);
    let now = repo.sh(&["rev-parse", "HEAD"]);
    assert!(push_again(&repo.git, &seen, &now, &Cancel::default()).is_err());
    repo.sh(&["switch", "-q", "main"]);
    assert!(push_again(&repo.git, &seen, &seen.head, &Cancel::default()).is_err());
    push_again(&repo.git, &seen, &now, &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "origin/main"]), repo.sh(&["rev-parse", "HEAD"]));
    assert_eq!(repo.sh(&["log", "-1", "--format=%s"]), "Merge remote-tracking branch 'origin/main'");
}

#[test]
fn a_refusal_of_the_server_is_no_rejection() {
    let (_dir, bare, repo) = remote();
    std::fs::write(bare.join("hooks/pre-receive"), "#!/bin/sh\necho 'server says no'\nexit 1\n").unwrap();
    commit(&repo, "b", "mine");
    let error = push_now(&repo.git, &Cancel::default()).unwrap_err();
    assert!(error.output.contains("server says no") && !is_rejected(&error), "{error}");
}

#[test]
fn does_not_push_what_the_user_did_not_see() {
    let (_dir, _, repo) = remote();
    commit(&repo, "b", "seen");
    let seen = outgoing(&repo.git).unwrap();
    commit(&repo, "b", "not seen");
    let changed = "The branch changed in the meantime. Try again.";
    assert_eq!(push(&repo.git, &seen, false, &Cancel::default()).unwrap_err().output, changed);
    repo.sh(&["switch", "-q", "-c", "other", &seen.head]);
    assert_eq!(push(&repo.git, &seen, false, &Cancel::default()).unwrap_err().output, changed);
}

#[test]
fn the_target_can_be_on_another_remote() {
    let (_dir, path, repo) = remote();
    repo.sh(&["remote", "add", "fork", path.to_str().unwrap()]);
    for (key, value) in [("remote.pushDefault", "fork"), ("branch.main.pushRemote", "fork")] {
        repo.sh(&["config", key, value]);
        let target = outgoing(&repo.git).unwrap();
        assert_eq!(target.label(), "main → fork/main (new branch)");
        repo.sh(&["config", "--unset", key]);
    }
    repo.sh(&["config", "branch.main.pushRemote", "fork"]);
    commit(&repo, "b", "two");
    push_now(&repo.git, &Cancel::default()).unwrap();
    // A pull still comes from the first remote.
    assert_eq!(repo.sh(&["rev-parse", "--abbrev-ref", "@{upstream}"]), "origin/main");
    assert_eq!(repo.sh(&["rev-parse", "fork/main"]), repo.sh(&["rev-parse", "HEAD"]));
}

#[test]
fn an_address_is_no_remote() {
    let (_dir, _, repo) = remote();
    repo.sh(&["config", "branch.main.pushRemote", "https://example.invalid/fork.git"]);
    let error = outgoing(&repo.git).unwrap_err();
    assert!(error.output.contains("https://example.invalid/fork.git"), "{error}");
}

#[test]
fn a_target_with_another_name_follows_the_configuration() {
    let (_dir, _, repo) = remote();
    repo.sh(&["switch", "-q", "-c", "mine", "--track", "origin/feature/x"]);
    // Git refuses this push without a configuration.
    let error = outgoing(&repo.git).unwrap_err();
    assert!(error.output.contains("origin/feature/x"), "{error}");
    for (value, target) in [("upstream", "origin/feature/x"), ("current", "origin/mine (new branch)")] {
        repo.sh(&["config", "push.default", value]);
        assert_eq!(outgoing(&repo.git).unwrap().label(), format!("mine → {target}"));
    }
}

#[test]
fn a_push_rule_names_the_target() {
    let (_dir, _, repo) = remote();
    repo.sh(&["config", "remote.origin.push", "refs/heads/*:refs/heads/me/*"]);
    commit(&repo, "b", "two");
    let target = outgoing(&repo.git).unwrap();
    assert_eq!(target.label(), "main → origin/me/main (new branch)");
    push_now(&repo.git, &Cancel::default()).unwrap();
    assert!(repo.sh(&["ls-remote", "origin"]).contains("refs/heads/me/main"));

    // A review server uses such a rule. A push to the normal branch goes around the review.
    repo.sh(&["config", "remote.origin.push", "HEAD:refs/for/main"]);
    assert!(outgoing(&repo.git).unwrap_err().output.contains("push rule"));
}

#[test]
fn a_tag_with_the_name_of_the_branch_changes_nothing() {
    let (_dir, _, repo) = remote();
    repo.sh(&["tag", "main"]);
    commit(&repo, "b", "two");
    let target = outgoing(&repo.git).unwrap();
    assert_eq!((target.label().as_str(), target.protected), ("main → origin/main", true));
    push_now(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["ls-remote", "origin", "refs/heads/heads/main"]), "");

    // The first push of a branch looks for its remote by its name.
    repo.sh(&["remote", "add", "fork", "nowhere"]);
    create(&repo.git, "v1", None).unwrap();
    repo.sh(&["tag", "v1"]);
    repo.sh(&["config", "branch.v1.remote", "fork"]);
    assert_eq!(git_client_lite::branches::push_remote(&repo.git).unwrap(), "fork");
}

#[test]
fn lists_commits_that_only_another_remote_has() {
    let (_dir, path, repo) = remote();
    create(&repo.git, "work", None).unwrap();
    commit(&repo, "b", "internal");
    push_now(&repo.git, &Cancel::default()).unwrap();
    repo.sh(&["remote", "add", "public", path.to_str().unwrap()]);
    repo.sh(&["update-ref", "refs/remotes/public/main", "main"]);
    repo.sh(&["config", "remote.pushDefault", "public"]);
    assert_eq!(subjects(&outgoing(&repo.git).unwrap().commits), ["internal"]);
}
