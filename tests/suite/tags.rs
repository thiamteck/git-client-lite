use crate::common::TestRepo;
use git_client_lite::git::Cancel;
use git_client_lite::tags::*;
use std::path::Path;

fn one_commit() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "a");
    repo.commit_all("one");
    repo
}

#[test]
fn lists_the_newest_tag_first() {
    let repo = one_commit();
    for (name, date) in [("a", "2026-02-01T00:00:00Z"), ("b", "2026-03-01T00:00:00Z"), ("c", "2026-01-01T00:00:00Z")] {
        let git = repo.git.with_env("GIT_COMMITTER_DATE", Path::new(date));
        git.run(&["commit", "--quiet", "--allow-empty", "-m", name]).unwrap();
        create(&repo.git, name, "HEAD").unwrap();
    }
    assert_eq!(list(&repo.git).unwrap(), ["b", "a", "c"]);
}

#[test]
fn creates_a_tag_without_a_message() {
    let repo = one_commit();
    repo.sh(&["config", "tag.gpgSign", "true"]);
    create(&repo.git, "v1", "HEAD").unwrap();
    assert_eq!(repo.sh(&["cat-file", "-t", "refs/tags/v1"]), "commit");
}

#[test]
fn refuses_an_existing_tag() {
    let repo = one_commit();
    create(&repo.git, "v1", "HEAD").unwrap();
    let old = repo.sh(&["rev-parse", "refs/tags/v1"]);
    repo.sh(&["commit", "-q", "--allow-empty", "-m", "two"]);
    assert!(create(&repo.git, "v1", "HEAD").is_err());
    assert_eq!(repo.sh(&["rev-parse", "refs/tags/v1"]), old);
}

#[test]
fn pushes_one_tag() {
    let repo = one_commit();
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("remote.git");
    let bare = bare.to_str().unwrap();
    repo.sh(&["init", "-q", "--bare", bare]);
    repo.sh(&["remote", "add", "origin", bare]);
    repo.sh(&["branch", "v1"]);
    for name in ["v1", "v2"] {
        create(&repo.git, name, "HEAD").unwrap();
    }
    push(&repo.git, "v1", "origin", &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["--git-dir", bare, "for-each-ref", "--format=%(refname)"]), "refs/tags/v1");
}

#[test]
fn deletes_a_tag_and_keeps_the_branch() {
    let repo = one_commit();
    repo.sh(&["branch", "v1"]);
    create(&repo.git, "v1", "HEAD").unwrap();
    delete(&repo.git, "v1").unwrap();
    assert_eq!(repo.sh(&["for-each-ref", "--format=%(refname)"]), "refs/heads/main\nrefs/heads/v1");
}

#[test]
fn an_empty_repository_has_no_tags() {
    assert!(list(&TestRepo::new().git).unwrap().is_empty());
}
