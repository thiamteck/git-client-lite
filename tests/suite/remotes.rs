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
fn changes_only_the_first_of_two_urls() {
    let repo = TestRepo::new();
    add(&repo.git, "a.b", "one").unwrap();
    repo.sh(&["remote", "set-url", "--add", "a.b", "two"]);
    change(&repo.git, &remote("a.b", "one", None), "c", "o.*").unwrap();
    assert_eq!(repo.sh(&["config", "--get-all", "remote.c.url"]), "o.*\ntwo");
    change(&repo.git, &remote("c", "o.*", None), "c", "new").unwrap();
    assert_eq!(repo.sh(&["config", "--get-all", "remote.c.url"]), "new\ntwo");
    repo.sh(&["config", "remote.empty.fetch", "+refs/heads/*:refs/remotes/empty/*"]);
    change(&repo.git, &remote("empty", "", None), "empty", "x").unwrap();
    assert_eq!(repo.sh(&["config", "--get-all", "remote.empty.url"]), "x");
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
        // Without an escape, the slash is wrong here, but a user can type it.
        ("https://sam:se/c@ret@example.invalid/a", "https://sam:***@example.invalid/a"),
        ("https://example.invalid:8080/a@b", "https://example.invalid:8080/a@b"),
        ("https://sam@example.invalid:8080/a", "https://sam@example.invalid:8080/a"),
        ("git@example.invalid:a.git", "git@example.invalid:a.git"),
        (r"C:\a@b", r"C:\a@b"),
        ("", ""),
    ] {
        assert_eq!(hide_password(url), shown);
    }
    // Git makes the URL of a submodule from the one of the clone.
    let text = "fatal: clone of 'https://sam:secret@example.invalid/sub.git' failed";
    let shown = "fatal: clone of 'https://sam:***@example.invalid/sub.git' failed";
    assert_eq!(hide_password_in(text, "https://sam:secret@example.invalid/a.git"), shown);
    assert_eq!(hide_password_in(text, "https://example.invalid/a.git"), text);
}

#[test]
fn a_failed_change_hides_the_old_and_the_new_password() {
    let repo = TestRepo::new();
    let old = "https://sam:first@example.invalid/a";
    add(&repo.git, "origin", old).unwrap();
    repo.write(".git/config.lock", "");
    let error = change(&repo.git, &remote("origin", old, None), "origin", "https://kim:second@example.invalid/a");
    let text = error.unwrap_err().to_string();
    assert!(text.contains("sam:***@") && text.contains("kim:***@"), "{text}");
}
