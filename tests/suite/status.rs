use crate::common::TestRepo;
use git_client_lite::status::{Entry, Kind, Operation, Status, checks, key, load};
use std::collections::HashMap;

fn entry(path: &str, kind: Kind) -> Entry {
    let on_disk = kind != Kind::Deleted;
    Entry { path: path.into(), kind, on_disk }
}

fn status(repo: &TestRepo) -> Status {
    load(&repo.git).unwrap()
}

#[test]
fn all_kinds() {
    let repo = TestRepo::new();
    let long = (0..30).map(|i| format!("line {i}\n")).collect::<String>();
    for name in ["changed", "gone", "same"] {
        repo.write(name, name);
    }
    repo.write("old name", &long);
    repo.commit_all("one");
    repo.write("changed", "new");
    repo.write("added", "x");
    repo.sh(&["add", "added"]);
    repo.delete("gone");
    repo.sh(&["mv", "old name", "new name"]);
    repo.write("folder/sub/untracked", "x");
    let mut entries = status(&repo).entries;
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(
        entries,
        [
            entry("added", Kind::Added),
            entry("changed", Kind::Modified),
            entry("folder/sub/untracked", Kind::Unversioned),
            entry("gone", Kind::Deleted),
            entry("new name", Kind::Renamed { from: "old name".into() }),
        ]
    );
}

#[test]
fn removed_from_index_only() {
    let repo = TestRepo::new();
    repo.write("b.txt", "b");
    repo.commit_all("one");
    repo.sh(&["rm", "-q", "--cached", "b.txt"]);
    assert_eq!(
        status(&repo).entries,
        [Entry { path: "b.txt".into(), kind: Kind::Deleted, on_disk: true }, entry("b.txt", Kind::Unversioned)]
    );
}

#[test]
fn added_and_then_deleted_is_not_a_change() {
    let repo = TestRepo::new();
    repo.write("a", "a");
    repo.commit_all("one");
    repo.write("b", "b");
    repo.sh(&["add", "b"]);
    repo.delete("b");
    assert_eq!(status(&repo).entries, []);
}

#[test]
fn renamed_and_then_deleted() {
    let repo = TestRepo::new();
    repo.write("old", "some content\nof this file\n");
    repo.commit_all("one");
    repo.sh(&["mv", "old", "new"]);
    repo.delete("new");
    assert_eq!(status(&repo).entries, [entry("old", Kind::Deleted)]);
}

#[test]
fn special_names() {
    let repo = TestRepo::new();
    repo.write("b [1] 文.txt", "x");
    assert_eq!(status(&repo).entries, [entry("b [1] 文.txt", Kind::Unversioned)]);
}

#[test]
fn no_commits() {
    let repo = TestRepo::new();
    repo.write("a", "a");
    let status = status(&repo);
    assert!(!status.has_commits && !status.detached);
    assert_eq!(status.head, "main");
    assert_eq!(status.entries, [entry("a", Kind::Unversioned)]);
}

#[test]
fn detached() {
    let repo = TestRepo::new();
    repo.write("a", "a");
    repo.commit_all("one");
    repo.sh(&["switch", "-q", "--detach"]);
    let status = status(&repo);
    assert!(status.detached && status.has_commits);
    assert_eq!(status.head, repo.sh(&["rev-parse", "HEAD"])[..7]);
}

#[test]
fn merge_with_conflict() {
    let repo = TestRepo::conflict();
    let status = status(&repo);
    assert_eq!(status.operation, Operation::Merge);
    assert_eq!(status.entries, [entry("a", Kind::Conflicted)]);
}

#[test]
fn other_operations() {
    let repo = TestRepo::conflict();
    assert_eq!(status(&repo).operation, Operation::Merge);
    repo.sh(&["merge", "--abort"]);
    assert_eq!(status(&repo).operation, Operation::None);
    for (command, expected) in [("cherry-pick", Operation::CherryPick), ("rebase", Operation::Rebase)] {
        assert!(repo.git.run(&[command, "side"]).is_err());
        assert_eq!(status(&repo).operation, expected);
        repo.sh(&[command, "--abort"]);
    }
}

#[test]
fn ahead_and_behind() {
    let origin = TestRepo::new();
    origin.write("a", "a");
    origin.commit_all("one");
    let repo = TestRepo::clone_of(origin.git.root());
    origin.write("b", "b");
    origin.commit_all("two");
    repo.write("c", "c");
    repo.commit_all("three");
    repo.sh(&["fetch", "-q"]);
    let status = status(&repo);
    assert_eq!((status.upstream.as_deref(), status.ahead, status.behind), (Some("origin/main"), 1, 1));
}

#[test]
fn default_checks() {
    let entries = [entry("m", Kind::Modified), entry("d", Kind::Deleted)];
    assert_eq!(checks(&HashMap::new(), &entries), HashMap::from([("m".into(), true), ("d".into(), true)]));
}

#[test]
fn missing_files_start_unchecked_next_to_unversioned_files() {
    let staged = Entry { path: "s".into(), kind: Kind::Deleted, on_disk: true };
    let entries = [entry("d", Kind::Deleted), staged, entry("u", Kind::Unversioned)];
    let expected = HashMap::from([("d".into(), false), ("s".into(), true), ("u?".into(), false)]);
    assert_eq!(checks(&HashMap::new(), &entries), expected);
}

#[test]
fn a_choice_of_the_user_stays() {
    let old = HashMap::from([("m".into(), false), ("u?".into(), true), ("gone".into(), true)]);
    let entries = [entry("m", Kind::Modified), entry("u", Kind::Unversioned)];
    assert_eq!(checks(&old, &entries), HashMap::from([("m".into(), false), ("u?".into(), true)]));
    assert_eq!(key(&entries[1]), "u?");
}

#[test]
fn a_removed_file_that_is_ignored_is_still_on_disk() {
    let repo = TestRepo::new();
    repo.write("b.txt", "b");
    repo.write(".gitignore", "b.txt\n");
    repo.sh(&["add", "-f", "b.txt"]);
    repo.commit_all("one");
    repo.sh(&["rm", "-q", "--cached", "b.txt"]);
    assert_eq!(status(&repo).entries, [Entry { path: "b.txt".into(), kind: Kind::Deleted, on_disk: true }]);
}

#[test]
fn several_commits_are_a_sequence() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.write("b", "side\n");
    repo.commit_all("side 2");
    repo.sh(&["switch", "-q", "main"]);
    assert!(repo.git.run(&["cherry-pick", "side"]).is_ok());
    assert!(repo.git.run(&["cherry-pick", "side~1"]).is_err());
    assert!(status(&repo).can_solve() && !status(&repo).sequence);
    repo.sh(&["cherry-pick", "--abort"]);
    assert!(repo.git.run(&["cherry-pick", "side~1", "side"]).is_err());
    let status = status(&repo);
    assert!(status.sequence && status.is_open() && !status.can_solve());
}

#[test]
fn a_sequence_stays_open_after_a_commit_in_a_terminal() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.write("b", "side\n");
    repo.commit_all("side 2");
    repo.sh(&["switch", "-q", "main"]);
    assert!(repo.git.run(&["cherry-pick", "side~1", "side"]).is_err());
    repo.write("a", "solved\n");
    repo.commit_all("solved");
    let status = status(&repo);
    assert_eq!(status.operation, Operation::None);
    assert!(status.is_open() && !status.can_solve());
}

#[test]
fn finds_partly_staged_files() {
    let repo = TestRepo::two_sides();
    repo.write("a", "staged\n");
    repo.write("b", "staged\n");
    repo.write("new", "staged\n");
    repo.sh(&["add", "."]);
    repo.write("b", "edited again\n");
    repo.delete("new");
    let status = status(&repo);
    assert_eq!(status.staged, ["a", "b", "new"]);
    assert_eq!(status.partly_staged, ["b", "new"]);
    assert!(status.operation_files.is_empty() && !status.is_open());
}

#[test]
fn conflicts_of_a_stash_can_be_solved() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    repo.sh(&["stash", "-q"]);
    repo.write("a", "other\n");
    repo.commit_all("other");
    assert!(repo.git.run(&["stash", "apply"]).is_err());
    let status = status(&repo);
    assert_eq!(status.operation, Operation::None);
    assert!(status.has_conflicts() && status.is_open() && status.can_solve());
}
