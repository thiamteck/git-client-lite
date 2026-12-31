use crate::common::TestRepo;
use git_client_lite::git::Cancel;
use git_client_lite::remotes::*;

fn remote(name: &str, url: &str, push_url: Option<&str>) -> Remote {
    Remote { name: name.into(), url: url.into(), push_url: push_url.map(String::from) }
}

/// A clone, and its source.
fn cloned() -> (TestRepo, TestRepo, String) {
    let source = TestRepo::new();
    source.write("a", "one\n");
    source.commit_all("one");
    let repo = TestRepo::clone_of(source.git.root());
    let url = repo.sh(&["config", "remote.origin.url"]);
    (source, repo, url)
}

fn refs(repo: &TestRepo) -> String {
    repo.sh(&["for-each-ref", "--format=%(refname)", "refs/remotes"])
}

#[test]
fn lists_the_urls_as_the_user_wrote_them() {
    let repo = TestRepo::new();
    assert_eq!(list(&repo.git).unwrap(), []);
    repo.sh(&["config", "url.https://example.invalid/.insteadOf", "short:"]);
    add(&repo.git, " Up/Stream.x ", " short:x ").unwrap();
    add(&repo.git, "b", "one").unwrap();
    repo.sh(&["remote", "set-url", "--push", "b", "two"]);
    repo.sh(&["remote", "set-url", "--add", "b", "three"]);
    repo.sh(&["config", "remote.empty.fetch", "+refs/heads/*:refs/remotes/empty/*"]);
    let expected = [remote("Up/Stream.x", "short:x", None), remote("b", "one", Some("two")), remote("empty", "", None)];
    assert_eq!(list(&repo.git).unwrap(), expected);
}

#[test]
fn refuses_bad_names_and_urls() {
    let (_source, repo, url) = cloned();
    for (name, address) in [("", "x"), ("-x", "x"), ("a b", "x"), ("origin", "x"), ("Origin", "x"), ("ok", " ")] {
        assert!(add(&repo.git, name, address).is_err(), "{name}");
    }
    let origin = remote("origin", &url, None);
    for (name, address) in [("", "x"), ("-x", "x"), ("a b", "x"), ("ok", ""), ("ORIGIN", "x")] {
        assert!(change(&repo.git, &origin, name, address).is_err(), "{name}");
    }
    assert_eq!(list(&repo.git).unwrap(), [origin]);
}

#[test]
fn a_new_name_keeps_the_connected_branch() {
    let (_source, repo, url) = cloned();
    let origin = remote("origin", &url, None);
    change(&repo.git, &origin, "company", &url).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "--abbrev-ref", "main@{upstream}"]), "company/main");
    assert_eq!(refs(&repo), "refs/remotes/company/HEAD\nrefs/remotes/company/main");
    let company = remote("company", &url, None);
    change(&repo.git, &company, "company", "other").unwrap();
    assert_eq!(list(&repo.git).unwrap(), [remote("company", "other", None)]);
}

#[test]
fn removes_only_the_local_entry() {
    let (source, repo, url) = cloned();
    add(&repo.git, "second", &url).unwrap();
    fetch(&repo.git, "second", &Cancel::default()).unwrap();
    assert!(refs(&repo).contains("refs/remotes/second/main"));
    remove(&repo.git, "origin").unwrap();
    // New versions of Git also create `HEAD` here.
    assert!(refs(&repo).contains("second/main") && !refs(&repo).contains("origin"));
    assert_eq!(repo.sh(&["log", "--format=%s", "main"]), "one");
    assert_eq!(source.sh(&["branch", "--format=%(refname:short)"]), "main");
}

#[test]
fn a_fetch_of_a_new_url_removes_old_branches() {
    let (source, repo, _) = cloned();
    source.sh(&["switch", "-qc", "next"]);
    source.sh(&["branch", "-qD", "main"]);
    fetch(&repo.git, "origin", &Cancel::default()).unwrap();
    assert!(refs(&repo).contains("origin/next") && !refs(&repo).contains("origin/main"));
}

#[test]
fn hides_only_the_password() {
    for (url, shown) in [
        ("https://sam:secret@example.invalid/a.git", "https://sam:***@example.invalid/a.git"),
        ("https://sam:se@cret@example.invalid/a@b:c", "https://sam:***@example.invalid/a@b:c"),
        ("https://sam@example.invalid:8080/a", "https://sam@example.invalid:8080/a"),
        ("git@example.invalid:a.git", "git@example.invalid:a.git"),
        (r"C:\a@b", r"C:\a@b"),
        ("", ""),
    ] {
        assert_eq!(hide_password(url), shown);
    }
}
