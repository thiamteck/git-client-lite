use crate::common::TestRepo;
use git_client_lite::git::GitError;
use git_client_lite::history::*;
use git_client_lite::notes::{self, Notes};
use git_client_lite::rebase::{Outcome, abort};
use git_client_lite::status::{self, Kind};

/// Five commits, `c1` to `c5`. Each one adds a file and a line to `all`.
fn five() -> TestRepo {
    let repo = TestRepo::new();
    for i in 1..=5 {
        repo.write(&format!("f{i}"), "x\n");
        repo.write("all", &(1..=i).map(|i| format!("{i}\n")).collect::<String>());
        repo.sh(&["add", "-A"]);
        let (author, date) =
            (format!("--author=Ann {i} <ann{i}@example.invalid>"), format!("--date=2026-01-0{i} 10:00 +0300"));
        repo.sh(&["commit", "-q", "-m", &format!("c{i}"), &author, &date]);
    }
    repo
}

/// Returns the commits with these numbers.
fn hashes(repo: &TestRepo, numbers: &[usize]) -> Vec<String> {
    numbers.iter().map(|i| repo.sh(&["rev-parse", &format!("HEAD~{}", 5 - i)])).collect()
}

fn list(repo: &TestRepo) -> String {
    repo.sh(&["log", "--format=%s|%an|%ad", "--date=format:%d %H %z"]).replace('\n', ", ")
}

fn refusal(repo: &TestRepo, numbers: &[usize]) -> String {
    let before = repo.sh(&["rev-parse", "HEAD"]);
    let error: GitError = check(&repo.git, &hashes(repo, numbers)).unwrap_err();
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), before);
    error.output
}

#[test]
fn edits_the_message_of_any_commit() {
    let text = "Größe: 书\n\n# Heading\n\ntext";
    for i in [1, 3, 5] {
        let repo = five();
        repo.write("f1", "open\n");
        repo.write("known", "known\n");
        repo.sh(&["add", "-N", "known"]);
        repo.write("unversioned", "u\n");
        let (tree, before) = (repo.sh(&["rev-parse", "HEAD^{tree}"]), list(&repo));
        let selection = check(&repo.git, &hashes(&repo, &[i])).unwrap();
        assert_eq!((selection.message.as_str(), selection.pushed), (format!("c{i}").as_str(), 0));
        assert_eq!(
            replace(&repo.git, &selection, &format!("{}\r\n\r\n", text.replace('\n', "\r\n"))).unwrap(),
            Outcome::Done
        );
        assert_eq!(list(&repo), before.replace(&format!("c{i}|"), "Größe: 书|"));
        assert_eq!(repo.sh(&["log", "-1", "--format=%B", &format!("HEAD~{}", 5 - i)]), text);
        assert_eq!(repo.sh(&["rev-parse", "HEAD^{tree}"]), tree);
        assert_eq!([repo.read("f1"), repo.read("known"), repo.read("unversioned")], ["open\n", "known\n", "u\n"]);
        assert_eq!(repo.sh(&["branch", "--show-current"]), "main");
    }
}

#[test]
fn a_message_needs_text() {
    let repo = five();
    let selection = check(&repo.git, &hashes(&repo, &[3])).unwrap();
    assert!(replace(&repo.git, &selection, " \n\n").unwrap_err().output.contains("message"));
}

#[test]
fn squashes_commits_that_are_next_to_each_other() {
    for (numbers, expected) in [
        // The order of the selection has no effect.
        (vec![3, 4, 2], "c5|Ann 5|05 10 +0300, new|Ann 2|02 10 +0300, c1|Ann 1|01 10 +0300"),
        (vec![1, 2, 3, 4, 5], "new|Ann 1|01 10 +0300"),
    ] {
        let repo = five();
        let tree = repo.sh(&["rev-parse", "HEAD^{tree}"]);
        let selection = check(&repo.git, &hashes(&repo, &numbers)).unwrap();
        if numbers.len() == 3 {
            assert_eq!(selection.message, "c2\n\nc3\n\nc4");
            assert_eq!(selection.subjects, ["c4", "c3", "c2"]);
        }
        assert_eq!(replace(&repo.git, &selection, "new").unwrap(), Outcome::Done);
        assert_eq!(list(&repo), expected);
        assert_eq!(repo.sh(&["rev-parse", "HEAD^{tree}"]), tree);
    }
}

#[test]
fn drops_commits() {
    let repo = five();
    repo.write("f1", "open\n");
    let selection = check(&repo.git, &hashes(&repo, &[4, 5])).unwrap();
    assert_eq!(drop(&repo.git, &selection).unwrap(), Outcome::Done);
    assert_eq!(repo.sh(&["log", "--format=%s"]), "c3\nc2\nc1");
    assert_eq!((repo.read("all"), repo.read("f1")), ("1\n2\n3\n".into(), "open\n".into()));
    assert!(!repo.git.is_on_disk("f5"));
}

#[test]
fn a_drop_with_a_conflict_is_a_rebase() {
    let repo = five();
    let before = repo.sh(&["rev-parse", "HEAD"]);
    let selection = check(&repo.git, &hashes(&repo, &[3])).unwrap();
    assert_eq!(drop(&repo.git, &selection).unwrap(), Outcome::Stopped);
    let status = status::load(&repo.git).unwrap();
    assert_eq!(status.rebase.as_ref().unwrap().subject, "c4");
    assert!(status.entries.iter().any(|entry| entry.path == "all" && entry.kind == Kind::Conflicted));
    abort(&repo.git).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), before);
}

#[test]
fn refuses_what_it_cannot_do() {
    let repo = five();
    assert!(refusal(&repo, &[2, 4]).contains("next to each other"));
    let first = check(&repo.git, &hashes(&repo, &[1])).unwrap();
    assert!(drop(&repo.git, &first).unwrap_err().output.contains("first commit"));

    repo.sh(&["switch", "-q", "-c", "other", "HEAD~1"]);
    repo.write("other", "o\n");
    repo.commit_all("other");
    let other = repo.sh(&["rev-parse", "HEAD"]);
    repo.sh(&["switch", "-q", "main"]);
    assert!(check(&repo.git, &[other]).unwrap_err().output.contains("current branch"));

    repo.write("f1", "staged\n");
    repo.sh(&["add", "f1"]);
    repo.write("f1", "open\n");
    assert!(refusal(&repo, &[3]).contains("partly staged"));
    repo.sh(&["reset", "-q", "--hard"]);

    repo.sh(&["merge", "-q", "--no-edit", "other"]);
    let merge = repo.sh(&["rev-parse", "HEAD"]);
    let before = repo.sh(&["rev-parse", "HEAD^"]);
    for hash in [&merge, &before] {
        assert!(check(&repo.git, std::slice::from_ref(hash)).unwrap_err().output.contains("merge commit"), "{hash}");
    }
}

#[test]
fn a_remote_branch_can_protect_a_commit() {
    let repo = five();
    repo.sh(&["remote", "add", "origin", "nowhere"]);
    repo.sh(&["update-ref", "refs/remotes/origin/feature/main", "HEAD~1"]);
    // The commits 3 and 4 are on the remote, and the commit 5 is not.
    assert_eq!(check(&repo.git, &hashes(&repo, &[3])).unwrap().pushed, 2);
    assert_eq!(check(&repo.git, &hashes(&repo, &[5])).unwrap().pushed, 0);
    repo.sh(&["update-ref", "refs/remotes/origin/Main", "HEAD~2"]);
    assert!(refusal(&repo, &[3]).contains("origin/Main"));
    assert_eq!(check(&repo.git, &hashes(&repo, &[4])).unwrap().pushed, 1);

    // The user can choose other names.
    notes::save(&repo.git, &Notes { protected: Some("feature/*".into()), ..Notes::default() }).unwrap();
    assert!(refusal(&repo, &[4]).contains("origin/feature/main"));
    assert!(check(&repo.git, &hashes(&repo, &[5])).is_ok());
    std::fs::remove_file(repo.git.git_path("git-client-lite.txt")).unwrap();
    std::fs::create_dir(repo.git.git_path("git-client-lite.txt")).unwrap();
    assert!(check(&repo.git, &hashes(&repo, &[5])).is_err());
}

#[test]
fn stops_if_the_branch_changed_after_the_question() {
    let repo = five();
    let selection = check(&repo.git, &hashes(&repo, &[4])).unwrap();
    repo.write("later", "l\n");
    repo.commit_all("later");
    let before = list(&repo);
    for result in [replace(&repo.git, &selection, "new"), drop(&repo.git, &selection)] {
        assert!(result.unwrap_err().output.contains("in the meantime"));
    }
    assert_eq!(list(&repo), before);
}

#[test]
fn keeps_a_file_that_git_does_not_track_anymore() {
    let repo = five();
    repo.write("secret", "old\n");
    repo.commit_all("add");
    repo.sh(&["rm", "-q", "--cached", "secret"]);
    repo.write(".gitignore", "secret\n");
    repo.sh(&["add", ".gitignore"]);
    repo.sh(&["commit", "-q", "-m", "stop"]);
    repo.write("secret", "precious\n");
    let head = repo.sh(&["rev-parse", "HEAD"]);
    let hash = |rev: &str| vec![repo.sh(&["rev-parse", rev])];
    let results = [
        check(&repo.git, &hash("HEAD~1")).and_then(|selection| replace(&repo.git, &selection, "new")),
        // Git adds and removes the file in the commits after this one.
        check(&repo.git, &hash("HEAD~2")).and_then(|selection| replace(&repo.git, &selection, "new")),
        check(&repo.git, &hash("HEAD")).and_then(|selection| drop(&repo.git, &selection)),
    ];
    for result in results {
        let error = result.unwrap_err();
        assert!(error.output.contains("does not track") && error.output.ends_with("\nsecret"), "{error}");
    }
    assert_eq!((repo.read("secret"), repo.sh(&["rev-parse", "HEAD"])), ("precious\n".into(), head));
    // The file is not in the way of the last message.
    let selection = check(&repo.git, &hash("HEAD")).unwrap();
    assert_eq!(replace(&repo.git, &selection, "new").unwrap(), Outcome::Done);
    assert_eq!(repo.read("secret"), "precious\n");
}

#[test]
fn does_not_cut_off_the_history_of_a_shallow_clone() {
    let source = five();
    let url = format!("file://{}", source.git.root().to_str().unwrap().replace('\\', "/"));
    let repo = TestRepo::new();
    repo.sh(&["fetch", "-q", "--depth=2", &url, "main"]);
    repo.sh(&["reset", "-q", "--hard", "FETCH_HEAD"]);
    let oldest = repo.sh(&["rev-parse", "HEAD~1"]);
    assert!(check(&repo.git, &[oldest]).unwrap_err().output.contains("older history"));
}

#[test]
fn keeps_names_and_messages_with_another_encoding() {
    let repo = five();
    repo.sh(&["commit", "-q", "--amend", "-m", "Größe", "--author", "Jörg <j@example.invalid>"]);
    repo.sh(&["config", "i18n.logOutputEncoding", "ISO-8859-1"]);
    let selection = check(&repo.git, &hashes(&repo, &[5])).unwrap();
    assert_eq!(selection.message, "Größe");
    replace(&repo.git, &selection, "Maß").unwrap();
    assert_eq!(repo.sh(&["log", "-1", "--encoding=UTF-8", "--format=%an %s"]), "Jörg Maß");
}

#[test]
fn the_messages_of_later_commits_stay_the_same() {
    let repo = five();
    let text = "Title\n\n\n# two empty lines  \n\nend\n";
    repo.sh(&["commit", "-q", "--amend", "--cleanup=verbatim", "-m", text]);
    let before = repo.sh(&["cat-file", "commit", "HEAD"]);
    let selection = check(&repo.git, &hashes(&repo, &[2])).unwrap();
    replace(&repo.git, &selection, "new").unwrap();
    let body = |commit: &str| commit.split_once("\n\n").unwrap().1.to_string();
    assert_eq!(body(&repo.sh(&["cat-file", "commit", "HEAD"])), body(&before));
}
