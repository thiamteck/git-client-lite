use crate::common::TestRepo;
use git_client_lite::commit::*;
use git_client_lite::diff::worktree_blocks;
use git_client_lite::git::{Git, GitError};
use git_client_lite::part::Choice;
use git_client_lite::status::{self, Entry, Kind};
use std::collections::HashMap;
use std::fs;

/// Commits the given paths, as if the user had checked every entry with that path.
fn commit_paths(git: &Git, paths: &[&str], amend: bool) -> Result<(), GitError> {
    let entries: Vec<Entry> =
        status::load(git).unwrap().entries.into_iter().filter(|e| paths.contains(&e.path.as_str())).collect();
    assert!(entries.len() >= paths.len(), "missing entries: {entries:?}");
    commit(git, &entries, &HashMap::new(), "message", &Options { amend, ..Options::default() })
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
    commit(&repo.git, &entries, &HashMap::new(), "message", &Options::default()).unwrap();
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
    commit(&repo.git, &[], &HashMap::new(), "new subject", &Options { amend: true, ..Options::default() }).unwrap();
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
    commit(&repo.git, &[], &HashMap::new(), "a\n\n#12 fixed", &Options { amend: true, ..Options::default() }).unwrap();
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
    commit_merge(&repo.git, "merged", false).unwrap();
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
    assert!(commit_merge(&repo.git, "merged", false).is_err());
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

const TEN: &str = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n";
/// The first block adds two lines, so the second one is not at the line of the diff if the first one is left out.
const TWO_BLOCKS: &str = "0\nx\ny\n1\n2\n3\n4\n5\n6\n7\n8\nend\n9\n";
const SECOND_BLOCK: &str = "0\n1\n2\n3\n4\n5\n6\n7\n8\nend\n9";

/// Checks only the second block of a file.
fn second_block(repo: &TestRepo, path: &str) -> HashMap<String, Choice> {
    let entry = status::load(&repo.git).unwrap().entries.into_iter().find(|entry| entry.path == path).unwrap();
    let mut choice = Choice::new(&worktree_blocks(&repo.git, &entry).unwrap(), false);
    choice.flip(1, None);
    HashMap::from([(path.to_string(), choice)])
}

fn commit_all_with(repo: &TestRepo, parts: &HashMap<String, Choice>, amend: bool) -> Result<(), GitError> {
    commit(
        &repo.git,
        &status::load(&repo.git).unwrap().entries,
        parts,
        "message",
        &Options { amend, ..Options::default() },
    )
}

fn ten_lines() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", TEN);
    repo.write("b", "one\n");
    repo.commit_all("base");
    repo.write("a", TWO_BLOCKS);
    repo
}

#[test]
fn commits_only_the_checked_blocks() {
    let repo = ten_lines();
    repo.write("b", "two\n");
    commit_all_with(&repo, &second_block(&repo, "a"), false).unwrap();
    assert_eq!(repo.sh(&["show", "HEAD:a"]), SECOND_BLOCK);
    assert_eq!(repo.sh(&["show", "HEAD:b"]), "two");
    assert_eq!(repo.read("a"), TWO_BLOCKS);
    assert_eq!(status_text(&repo), " M a");
}

#[test]
fn commits_a_block_of_a_renamed_file() {
    for (old, new) in [("a", "moved 中.txt"), ("a", "A")] {
        let repo = ten_lines();
        repo.sh(&["mv", old, new]);
        commit_all_with(&repo, &second_block(&repo, new), false).unwrap();
        assert!(last_commit(&repo).starts_with('R'), "{}", last_commit(&repo));
        assert_eq!(repo.sh(&["show", &format!("HEAD:{new}")]), SECOND_BLOCK);
        assert_eq!(repo.sh(&["-c", "core.quotepath=false", "diff", "--name-status"]), format!("M\t{new}"));
        assert_eq!(repo.sh(&["diff", "--cached", "--name-only"]), "");
    }
}

#[test]
fn amends_with_a_block() {
    let repo = ten_lines();
    commit_all_with(&repo, &second_block(&repo, "a"), true).unwrap();
    assert_eq!(repo.sh(&["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(repo.sh(&["show", "HEAD:a"]), SECOND_BLOCK);
    assert_eq!(status_text(&repo), " M a");
}

#[test]
fn a_failed_hook_keeps_the_index_and_the_file() {
    let repo = ten_lines();
    failing_hook(&repo);
    repo.write("b", "staged\n");
    repo.sh(&["add", "b"]);
    let staged = repo.sh(&["diff", "--cached"]);
    let error = commit_all_with(&repo, &second_block(&repo, "a"), false).unwrap_err();
    assert!(error.output.contains("hook says no"));
    assert_eq!(repo.sh(&["diff", "--cached"]), staged);
    assert_eq!(repo.read("a"), TWO_BLOCKS);
}

#[test]
fn a_changed_block_stops_the_commit() {
    let repo = ten_lines();
    repo.write("b", "two\n");
    let parts = second_block(&repo, "a");
    repo.write("a", &TWO_BLOCKS.replace("end", "END"));
    let error = commit_all_with(&repo, &parts, false).unwrap_err();
    assert_eq!(error.output, "The selected blocks changed in:\na\nLook at the changes again.");
    assert_eq!(repo.sh(&["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(status_text(&repo), " M a\n M b");
}

#[test]
fn a_block_keeps_windows_line_ends() {
    let repo = ten_lines();
    repo.sh(&["config", "core.autocrlf", "true"]);
    let windows = TWO_BLOCKS.replace('\n', "\r\n");
    repo.write("a", &windows);
    commit_all_with(&repo, &second_block(&repo, "a"), false).unwrap();
    assert_eq!(repo.sh(&["cat-file", "blob", "HEAD:a"]), SECOND_BLOCK);
    assert_eq!(repo.read("a"), windows);
}

#[test]
fn the_settings_of_the_user_do_not_stop_a_block() {
    let repo = ten_lines();
    for (name, value) in
        [("apply.whitespace", "error"), ("apply.ignoreWhitespace", "change"), ("diff.noprefix", "true")]
    {
        repo.sh(&["config", name, value]);
    }
    repo.write("a", &TWO_BLOCKS.replace("end", "end \t "));
    commit_all_with(&repo, &second_block(&repo, "a"), false).unwrap();
    assert_eq!(repo.sh(&["show", "HEAD:a"]), SECOND_BLOCK.replace("end", "end \t "));
}

#[test]
fn lists_the_messages_of_earlier_commits() {
    let repo = TestRepo::new();
    assert!(recent_messages(&repo.git).is_empty());
    let commit = |args: &[&str]| repo.sh(&[&["commit", "-q", "--allow-empty"], args].concat());
    commit(&["-m", "one"]);
    commit(&["-m", "two\n\nbody größe"]);
    commit(&["--amend", "-m", "better"]);
    repo.sh(&["switch", "-qc", "other"]);
    commit(&["-m", "one"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["reset", "-q", "--hard", "HEAD~1"]);
    // A commit of another person arrives without a commit in this repository, as in a pull.
    let other = repo.sh(&["commit-tree", "-p", "HEAD", "-m", "from another person", "HEAD^{tree}"]);
    repo.sh(&["merge", "-q", "--ff-only", &other]);
    // A user can set these.
    repo.sh(&["config", "i18n.logOutputEncoding", "ISO-8859-1"]);
    repo.sh(&["config", "log.showSignature", "true"]);
    assert_eq!(recent_messages(&repo.git), ["one", "better", "two\n\nbody größe"]);
    for i in 0..30 {
        commit(&["-m", &format!("number {i}")]);
    }
    let messages = recent_messages(&repo.git);
    assert_eq!((messages.len(), messages[0].as_str(), messages[24].as_str()), (25, "number 29", "number 5"));
}

const SAM: &str = "Sam Reader <sam@example.invalid>";

/// Returns the author, the name of the committer, and the number of sign-off lines of the last commit.
fn people(repo: &TestRepo) -> (String, String, usize) {
    let show = |format: &str| repo.sh(&["log", "-1", &format!("--format={format}")]);
    let lines = show("%B").lines().filter(|line| *line == "Signed-off-by: Test <test@example.invalid>").count();
    (show("%an <%ae>"), show("%cn"), lines)
}

#[test]
fn an_author_and_a_sign_off() {
    let sam = Options { author: Some(SAM.into()), sign_off: true, ..Options::default() };
    let expected = (SAM.to_string(), "Test".to_string(), 1);
    // A complete file, and a file with a choice of blocks. The second one uses another way to commit.
    for parts in [false, true] {
        let repo = ten_lines();
        let parts = if parts { second_block(&repo, "a") } else { HashMap::new() };
        let entries = status::load(&repo.git).unwrap().entries;
        commit(&repo.git, &entries, &parts, "message", &sam).unwrap();
        assert_eq!(people(&repo), expected);
        let amend = Options { amend: true, sign_off: true, author: None };
        commit(&repo.git, &[], &HashMap::new(), &last_message(&repo.git), &amend).unwrap();
        assert_eq!(people(&repo), expected);
    }
}

#[test]
fn a_sign_off_in_an_operation() {
    let repo = TestRepo::conflict();
    repo.write("a", "solved\n");
    repo.sh(&["add", "a"]);
    commit_merge(&repo.git, "merged", true).unwrap();
    assert_eq!(people(&repo).2, 1);

    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.sh(&["commit", "-q", "--amend", "--no-edit", "--author", SAM]);
    repo.sh(&["switch", "-q", "main"]);
    assert!(repo.git.run(&["cherry-pick", "side"]).is_err());
    repo.write("a", "solved\n");
    commit_operation(&repo.git, &["a"], "picked", true).unwrap();
    assert_eq!(people(&repo), (SAM.into(), "Test".into(), 1));
}

#[test]
fn knows_the_form_of_an_author() {
    assert!(is_author(SAM));
    for text in ["", "Sam", "<a@b>", " <a@b>", "Sam <>", "Sam <a> <b>", "Sam <a>\n", "S\nam <a>", "Sam <a> x"] {
        assert!(!is_author(text), "{text:?}");
    }
}

#[test]
fn lists_the_last_authors() {
    let repo = TestRepo::new();
    assert!(recent_authors(&repo.git).is_empty());
    for author in [SAM, "Ann <ann@example.invalid>", SAM] {
        repo.sh(&["commit", "-q", "--allow-empty", "-m", "x", "--author", author]);
    }
    assert_eq!(recent_authors(&repo.git), [SAM, "Ann <ann@example.invalid>"]);
}
