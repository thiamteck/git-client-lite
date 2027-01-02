use crate::common::TestRepo;
use git_client_lite::agent::*;
use git_client_lite::diff::file_blocks;
use git_client_lite::part::Choice;
use git_client_lite::state::Changes;
use git_client_lite::status;
use std::collections::HashMap;
use std::fs;

const CUT: &str = "[The app cut this diff here.]";

/// Collects all open changes.
fn all(repo: &TestRepo, amend: bool) -> Request {
    let entries = status::load(&repo.git).unwrap().entries;
    collect(&repo.git, &entries, &HashMap::new(), amend).unwrap()
}

fn request(diffs: &[&str]) -> Request {
    Request {
        files: (1..=diffs.len()).map(|i| format!("changed file{i}")).collect(),
        diffs: diffs.iter().map(|diff| diff.to_string()).collect(),
        subjects: vec!["feat: new".into(), "fix: old".into()],
        branch: "GCL-7-login".into(),
    }
}

#[test]
fn has_only_the_checked_blocks() {
    let repo = TestRepo::new();
    let text = |first: &str, last: &str| format!("{first}\n{}{last}\n", "same\n".repeat(9));
    repo.write("a", &text("one", "two"));
    repo.commit_all("base");
    repo.write("a", &text("CHECKED", "SECRET"));
    repo.write("b", "SECRET TOO\n");
    let mut entries = status::load(&repo.git).unwrap().entries;
    entries.retain(|entry| entry.path == "a");
    let blocks = file_blocks(&repo.git, &entries[0]).unwrap().blocks;
    let mut choice = Choice::new(&blocks, true);
    choice.flip(1, None);
    let index = || fs::read(repo.git.git_path("index")).unwrap();
    let (before, state) = (index(), repo.sh(&["status", "--porcelain"]));
    let request = collect(&repo.git, &entries, &HashMap::from([("a".into(), choice)]), false).unwrap();
    assert!(index() == before && repo.sh(&["status", "--porcelain"]) == state);
    assert_eq!(request.files, ["changed a"]);
    assert!(request.diffs[0].contains("+CHECKED"), "{}", request.diffs[0]);
    for text in [&request.diffs[0], &question(&request, Changes::Diff), &question(&request, Changes::Files)] {
        assert!(!text.contains("SECRET"), "{text}");
    }
}

#[test]
fn has_each_kind_of_file() {
    let repo = TestRepo::new();
    repo.write("changed 文", "one\n");
    repo.write("deleted", "x\n");
    repo.write("old", &"line\n".repeat(20));
    repo.commit_all("base");
    repo.write("changed 文", "two\ndiff --git a/x b/x\n");
    repo.delete("deleted");
    repo.sh(&["mv", "old", "renamed"]);
    repo.write("new", "new\n");
    fs::write(repo.git.root().join("picture"), [0, 1, 2, 255]).unwrap();
    let request = all(&repo, false);
    let files = ["changed changed 文", "deleted deleted", "new new", "new picture", "renamed renamed (from old)"];
    assert_eq!(request.files, files);
    assert_eq!(request.diffs.len(), 5);
    let words = ["+diff --git a/x b/x", "-x", "+new", "Binary files", "rename from old"];
    for (diff, word) in request.diffs.iter().zip(words) {
        assert!(diff.starts_with("diff --git ") && diff.contains(word), "{diff}");
    }
}

#[test]
fn amend_has_the_complete_commit() {
    let repo = TestRepo::new();
    for name in ["base", "a"] {
        repo.write(name, "1\n");
        repo.commit_all(name);
    }
    repo.write("b", "1\n");
    let request = all(&repo, true);
    assert_eq!((request.files, request.subjects), (vec!["new a".into(), "new b".into()], vec!["base".into()]));
    let request = all(&repo, false);
    assert_eq!((request.files, request.subjects), (vec!["new b".into()], vec!["a".into(), "base".into()]));
}

#[test]
fn the_first_commit() {
    for format in ["sha1", "sha256"] {
        let repo = TestRepo::with_hash(format);
        repo.write("a", "1\n");
        let request = all(&repo, false);
        assert_eq!((request.files.join(","), request.subjects.len()), ("new a".into(), 0));
        // With a staged file, there is an index.
        repo.sh(&["add", "a"]);
        assert_eq!(all(&repo, false).files, ["new a"]);
        repo.commit_all("first");
        repo.write("b", "1\n");
        let request = all(&repo, true);
        assert_eq!((request.files.join(","), request.subjects.len()), ("new a,new b".into(), 0));
    }
}

#[test]
fn has_the_last_subjects() {
    let repo = TestRepo::new();
    for i in 1..=16 {
        repo.sh(&["commit", "-q", "--allow-empty", "-m", &format!("fix: {i}\n\nA body"), "-m", "More"]);
    }
    repo.sh(&["switch", "-q", "-c", "side", "main~1"]);
    repo.sh(&["commit", "-q", "--allow-empty", "--date=2020-01-01T00:00:00Z", "-m", "side"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["merge", "-q", "--no-ff", "-m", "a merge", "side"]);
    repo.write("a", "1\n");
    let request = all(&repo, false);
    assert_eq!(request.subjects.len(), 15);
    assert!(request.subjects.contains(&"fix: 16".into()) && !request.subjects.contains(&"a merge".into()));
    assert_eq!(request.branch, "main");
    repo.sh(&["switch", "-q", "--detach"]);
    assert_eq!(all(&repo, false).branch, "");
}

#[test]
fn settings_of_the_user_do_not_change_the_diff() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.commit_all("base");
    repo.write("a", "two\n");
    let before = all(&repo, false);
    for (key, value) in [("diff.noprefix", "true"), ("diff.external", "false"), ("color.ui", "always")] {
        repo.sh(&["config", key, value]);
    }
    let after = all(&repo, false);
    assert_eq!((before.files, before.diffs), (after.files, after.diffs));
}

#[test]
fn a_long_diff_is_cut() {
    let (one, two) = ("a".repeat(1024), "b".repeat(1024));
    // One of these starts has its cut inside a character.
    for start in ["", "x", "xx"] {
        let long = start.to_string() + &"文".repeat(70_000);
        let text = question(&request(&[&one, &long, &two]), Changes::Diff);
        assert!(text.len() < LIMIT + 8 * 1024 && text.len() > LIMIT - 8, "{}", text.len());
        assert!(text.contains(&one) && text.contains(&two) && !text.contains('\u{fffd}'));
        assert!((1..=3).all(|i| text.contains(&format!("changed file{i}"))));
        assert_eq!(text.matches(CUT).count(), 1);
    }
    assert!(!question(&request(&[&one, &two]), Changes::Diff).contains(CUT));
}

#[test]
fn the_question_for_files_has_no_diff() {
    let text = question(&request(&["+first", "+second line"]), Changes::Files);
    assert!(text.contains("1.diff: changed file1, 6 bytes\n2.diff: changed file2, 12 bytes"), "{text}");
    assert!(!text.contains("+first") && !text.contains("+second"));
    for word in ["feat: new\nfix: old", "GCL-7-login", "Never invent one"] {
        assert!(text.contains(word), "{word}");
    }
}

#[test]
fn the_question_without_history() {
    let text = question(&Request { subjects: vec![], branch: String::new(), ..request(&["+x"]) }, Changes::Diff);
    assert!(text.contains("imperative") && text.contains("+x"), "{text}");
    assert!(!text.contains("earlier messages") && !text.contains("Branch:"), "{text}");
}
