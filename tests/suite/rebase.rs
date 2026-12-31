use crate::common::TestRepo;
use git_client_lite::git::Git;
use git_client_lite::merge::{Loaded, Take, accept, load, side_has_markers};
use git_client_lite::rebase::*;
use git_client_lite::status::{self, Kind, Operation, Status};

const MAIN: &str = "refs/heads/main";

/// The branch `dev` has two commits that change `a`, and `main` has another change of it.
/// A third commit of `dev` adds the file `c`. The file `k` is equal on both.
fn conflict() -> TestRepo {
    let repo = clean();
    repo.sh(&["switch", "-q", "main"]);
    repo.write("a", "main\n");
    repo.commit_all("main 2");
    repo.sh(&["switch", "-q", "dev"]);
    repo
}

/// The same, but without the change of `a` on `main`.
fn clean() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "base\n");
    repo.write("k", "k\n");
    repo.commit_all("base");
    repo.sh(&["switch", "-q", "-c", "dev"]);
    for (file, text) in [("a", "dev 1"), ("a", "dev 2"), ("c", "dev 3")] {
        repo.write(file, &format!("{text}\n"));
        repo.commit_all(text);
    }
    repo.sh(&["switch", "-q", "main"]);
    repo.write("m", "main\n");
    repo.commit_all("main 1");
    repo.sh(&["switch", "-q", "dev"]);
    repo
}

fn status(git: &Git) -> Status {
    status::load(git).unwrap()
}

fn subjects(repo: &TestRepo) -> String {
    repo.sh(&["log", "--format=%s"]).replace('\n', ", ")
}

#[test]
fn a_clean_rebase_keeps_all_open_changes() {
    let repo = clean();
    repo.write("k", "open\n");
    repo.write("staged", "staged\n");
    repo.sh(&["add", "staged"]);
    repo.write("known", "known\n");
    repo.sh(&["add", "-N", "known"]);
    repo.write("unversioned", "u\n");
    assert_eq!(start(&repo.git, MAIN).unwrap(), Outcome::Done);
    assert_eq!(subjects(&repo), "dev 3, dev 2, dev 1, main 1, base");
    assert_eq!(repo.sh(&["branch", "--show-current"]), "dev");
    for (file, text) in [("k", "open\n"), ("staged", "staged\n"), ("known", "known\n"), ("unversioned", "u\n")] {
        assert_eq!(repo.read(file), text);
    }
    let status = status(&repo.git);
    let kind = |path: &str| status.entries.iter().find(|entry| entry.path == path).map(|entry| entry.kind.clone());
    assert_eq!([kind("k"), kind("staged"), kind("known")], [Kind::Modified, Kind::Added, Kind::Added].map(Some));
    assert_eq!(kind("unversioned"), Some(Kind::Unversioned));
    assert_eq!(repo.sh(&["stash", "list"]), "");
}

#[test]
fn a_rebase_keeps_a_renamed_and_a_deleted_file() {
    let repo = clean();
    repo.sh(&["mv", "k", "k2"]);
    repo.delete("c");
    assert_eq!(start(&repo.git, MAIN).unwrap(), Outcome::Done);
    assert!(!repo.git.is_on_disk("k") && !repo.git.is_on_disk("c"));
    assert_eq!(repo.read("k2"), "k\n");
}

#[test]
fn a_partly_staged_file_stops_the_rebase_before_it_starts() {
    let repo = clean();
    repo.write("k", "staged\n");
    repo.sh(&["add", "k"]);
    repo.write("k", "edited again\n");
    let head = repo.sh(&["rev-parse", "HEAD"]);
    let error = start(&repo.git, MAIN).unwrap_err();
    assert!(error.output.contains("partly staged") && error.output.ends_with("\nk"), "{error}");
    assert_eq!((repo.sh(&["rev-parse", "HEAD"]), repo.sh(&["show", ":k"])), (head, "staged".into()));
}

#[test]
fn open_changes_that_do_not_fit_are_in_the_stash() {
    let repo = clean();
    repo.sh(&["switch", "-q", "main"]);
    repo.write("k", "main\n");
    repo.commit_all("main k");
    repo.sh(&["switch", "-q", "dev"]);
    repo.write("k", "open\n");
    assert_eq!(start(&repo.git, MAIN).unwrap(), Outcome::Stashed);
    assert_eq!(repo.sh(&["show", "stash@{0}:k"]), "open");
    let status = status(&repo.git);
    assert!(status.has_conflicts() && status.operation == Operation::None && status.can_solve());
}

#[test]
fn an_old_stash_is_no_problem() {
    let repo = clean();
    repo.write("k", "old\n");
    repo.sh(&["stash", "-q"]);
    repo.write("k", "open\n");
    assert_eq!(start(&repo.git, MAIN).unwrap(), Outcome::Done);
    assert_eq!(repo.read("k"), "open\n");
}

#[test]
fn stops_at_each_conflict_and_continues() {
    let repo = conflict();
    repo.write("k", "open\n");
    assert_eq!(start(&repo.git, MAIN).unwrap(), Outcome::Stopped);
    let now = status(&repo.git);
    assert_eq!((now.operation, now.head.as_str()), (Operation::Rebase, "dev"));
    assert!(now.can_solve() && now.has_conflicts());
    let step = |step, subject: &str| Some(status::Rebase { step, total: 3, subject: subject.into(), can_skip: true });
    assert_eq!(now.rebase, step(1, "dev 1"));
    assert_eq!(resume(&repo.git).unwrap_err().output, "Solve all conflicts first.");

    // The user edits the file again after the solution, and changes one more file.
    accept(&repo.git, "a", Take::Yours).unwrap();
    repo.write("a", "solved\n");
    repo.write("m", "also\n");
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Stopped);
    assert_eq!(repo.sh(&["show", "HEAD:a", "HEAD:m"]), "solved\nalso");
    assert_eq!(status(&repo.git).rebase, step(2, "dev 2"));

    let rebase = status(&repo.git).rebase.unwrap();
    assert_eq!(skip(&repo.git, &rebase).unwrap(), Outcome::Done);
    assert_eq!(subjects(&repo), "dev 3, dev 1, main 2, main 1, base");
    assert_eq!((repo.read("a"), repo.read("k")), ("solved\n".into(), "open\n".into()));
    let now = status(&repo.git);
    assert_eq!((now.operation, now.rebase, now.head.as_str()), (Operation::None, None, "dev"));
}

#[test]
fn a_solution_without_a_change_drops_the_commit() {
    let repo = conflict();
    start(&repo.git, MAIN).unwrap();
    accept(&repo.git, "a", Take::Theirs).unwrap();
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Stopped);
    assert_eq!(status(&repo.git).rebase.unwrap().subject, "dev 2");
    assert_eq!(subjects(&repo), "main 2, main 1, base");
}

#[test]
fn abort_restores_everything() {
    let repo = conflict();
    let head = repo.sh(&["rev-parse", "HEAD"]);
    repo.write("k", "open\n");
    start(&repo.git, MAIN).unwrap();
    repo.write("a", "half solved\n");
    assert_eq!(abort(&repo.git).unwrap(), Outcome::Done);
    assert_eq!(repo.sh(&["rev-parse", "dev"]), head);
    assert_eq!(repo.sh(&["branch", "--show-current"]), "dev");
    assert_eq!((repo.read("a"), repo.read("k")), ("dev 2\n".into(), "open\n".into()));
}

#[test]
fn yours_is_the_own_commit() {
    let repo = conflict();
    start(&repo.git, MAIN).unwrap();
    let Loaded::Merge(merge) = load(&repo.git, "a").unwrap() else { panic!("no panes") };
    assert_eq!((merge.yours.as_str(), merge.theirs.as_str()), ("dev 1\n", "main\n"));
    assert!(merge.result.contains("<<<<<<< yours\ndev 1\n"), "{}", merge.result);
    accept(&repo.git, "a", Take::Yours).unwrap();
    assert_eq!(repo.read("a"), "dev 1\n");
}

#[test]
fn a_deleted_file_names_the_right_side() {
    let repo = clean();
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["rm", "-q", "a"]);
    repo.commit_all("main deletes a");
    repo.sh(&["switch", "-q", "dev"]);
    start(&repo.git, MAIN).unwrap();
    let Loaded::Notice(text) = load(&repo.git, "a").unwrap() else { panic!("no notice") };
    assert!(text.starts_with("The other branch deleted this file, and your branch changed it."), "{text}");
    accept(&repo.git, "a", Take::Theirs).unwrap();
    assert!(!repo.git.is_on_disk("a"));
}

#[test]
fn looks_for_markers_in_the_right_side() {
    let repo = clean();
    repo.write("a", "<<<<<<< x\ndev\n>>>>>>> y\n");
    repo.commit_all("markers");
    repo.sh(&["reset", "-q", "--soft", "HEAD~4"]);
    repo.sh(&["commit", "-q", "-m", "one"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.write("a", "main\n");
    repo.commit_all("main 2");
    repo.sh(&["switch", "-q", "dev"]);
    start(&repo.git, MAIN).unwrap();
    assert!(side_has_markers(&repo.git, "a", Take::Yours));
    assert!(!side_has_markers(&repo.git, "a", Take::Theirs));
}

#[test]
fn shows_why_a_rebase_stops_without_a_conflict() {
    let repo = conflict();
    start(&repo.git, MAIN).unwrap();
    accept(&repo.git, "a", Take::Yours).unwrap();
    // The last commit adds this file.
    repo.write("c", "in the way\n");
    let error = resume(&repo.git).unwrap_err();
    assert!(error.output.contains("overwritten"), "{error}");
    // The rebase is still open, and the user can try again.
    let now = status(&repo.git);
    assert!(now.rebase.is_some() && !now.has_conflicts());
    assert_eq!(repo.read("c"), "in the way\n");
    repo.delete("c");
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Done);
    assert_eq!(subjects(&repo), "dev 3, dev 2, dev 1, main 2, main 1, base");
}

#[test]
fn an_unversioned_file_in_the_way_stops_the_rebase() {
    let repo = clean();
    repo.write("m", "mine\n");
    let error = start(&repo.git, MAIN).unwrap_err();
    assert!(error.output.contains("overwritten"), "{error}");
    assert_eq!((repo.read("m"), status(&repo.git).operation), ("mine\n".into(), Operation::None));
}

#[test]
fn a_moved_submodule_does_not_go_into_the_commit() {
    let repo = conflict();
    let inner = TestRepo::new();
    inner.write("x", "1");
    inner.commit_all("inner");
    let url = inner.git.root().to_str().unwrap();
    repo.sh(&["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", url, "sub"]);
    repo.commit_all("dev 4");
    let old = repo.sh(&["rev-parse", "HEAD:sub"]);
    // Move the submodule commit to the start of the branch, so it is there when the rebase stops.
    repo.sh(&["branch", "-q", "tip"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["cherry-pick", "tip"]);
    repo.sh(&["switch", "-q", "dev"]);
    start(&repo.git, MAIN).unwrap();
    let sub = repo.git.root().join("sub");
    let run = |args: &[&str]| {
        let out = std::process::Command::new("git").args(args).current_dir(&sub).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    run(&["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "-q", "--allow-empty", "-m", "2"]);
    accept(&repo.git, "a", Take::Yours).unwrap();
    resume(&repo.git).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "HEAD:sub"]), old);
}

#[test]
fn finishes_a_rebase_from_a_terminal() {
    let repo = conflict();
    assert!(repo.git.run(&["rebase", "main"]).is_err());
    assert_eq!(status(&repo.git).rebase.unwrap().step, 1);
    accept(&repo.git, "a", Take::Yours).unwrap();
    // An editor would wait forever.
    repo.sh(&["config", "core.editor", "false"]);
    let mut outcome = resume(&repo.git).unwrap();
    while outcome == Outcome::Stopped {
        accept(&repo.git, "a", Take::Yours).unwrap();
        outcome = resume(&repo.git).unwrap();
    }
    assert_eq!(subjects(&repo), "dev 3, dev 2, dev 1, main 2, main 1, base");
}

#[test]
fn the_apply_type_needs_a_terminal() {
    let repo = conflict();
    assert!(repo.git.run(&["rebase", "--apply", "main"]).is_err());
    let now = status(&repo.git);
    assert_eq!((now.operation, now.rebase.is_none(), now.can_solve()), (Operation::Rebase, true, false));
}

#[test]
fn a_rebase_does_not_start_during_another_operation() {
    let repo = TestRepo::conflict();
    assert_eq!(start(&repo.git, "refs/heads/side").unwrap_err().output, "Finish the open operation first.");
}

#[test]
fn checks_a_branch_before_a_rebase() {
    let repo = clean();
    let expected = Check { commits: 3, pushed: 0, merges: 0, up_to_date: false };
    assert_eq!(check(&repo.git, MAIN).unwrap(), expected);
    repo.sh(&["update-ref", "refs/remotes/origin/dev", "dev~1"]);
    repo.sh(&["merge", "-q", "--no-edit", "main"]);
    let expected = Check { commits: 4, pushed: 2, merges: 1, up_to_date: true };
    assert_eq!(check(&repo.git, MAIN).unwrap(), expected);
}

#[test]
fn a_rebase_follows_the_upstream_branch() {
    let repo = clean();
    repo.sh(&["branch", "-q", "--set-upstream-to=main"]);
    assert_eq!(check(&repo.git, "@{upstream}").unwrap().commits, 3);
    assert_eq!(start(&repo.git, "@{upstream}").unwrap(), Outcome::Done);
    assert_eq!(subjects(&repo), "dev 3, dev 2, dev 1, main 1, base");
}

#[test]
fn a_locked_file_does_not_hide_the_open_changes() {
    use std::os::windows::fs::OpenOptionsExt;
    let repo = clean();
    let head = repo.sh(&["rev-parse", "HEAD"]);
    repo.write("a", "open a\n");
    repo.write("k", "open k\n");
    // Another program reads the file, and does not let anybody delete it.
    let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(repo.git.root().join("k")).unwrap();
    let error = start(&repo.git, MAIN).unwrap_err();
    drop(lock);
    assert!(error.output.contains("Stash tab"), "{error}");
    assert_eq!([repo.sh(&["show", "stash@{0}:a"]), repo.sh(&["show", "stash@{0}:k"])], ["open a", "open k"]);
    assert_eq!((status(&repo.git).operation, repo.sh(&["rev-parse", "dev"])), (Operation::None, head));
}

#[test]
fn a_file_that_left_git_but_not_the_disk_stops_the_rebase() {
    for ignored in [false, true] {
        let repo = clean();
        if ignored {
            repo.write(".git/info/exclude", "k\n");
        }
        repo.sh(&["rm", "-q", "--cached", "k"]);
        let error = start(&repo.git, MAIN).unwrap_err();
        assert!(error.output.contains("still on the disk") && error.output.ends_with("\nk"), "{error}");
        assert_eq!((status(&repo.git).operation, repo.read("k")), (Operation::None, "k\n".into()));
    }
}

#[test]
fn a_step_that_fails_at_a_conflict_is_an_error() {
    let repo = conflict();
    start(&repo.git, MAIN).unwrap();
    let rebase = status(&repo.git).rebase.unwrap();
    repo.write(".git/index.lock", "");
    assert!(abort(&repo.git).unwrap_err().output.contains("index.lock"));
    assert!(skip(&repo.git, &rebase).unwrap_err().output.contains("index.lock"));
}

#[test]
fn a_commit_keeps_all_lines_of_its_message() {
    let text = "#42: fix\n\n# Heading\n\ntext";
    for terminal in [false, true] {
        let repo = conflict();
        repo.sh(&["reset", "-q", "--hard", "HEAD~2"]);
        repo.sh(&["commit", "-q", "--amend", "--cleanup=verbatim", "-m", text]);
        if terminal {
            assert!(repo.git.run(&["rebase", "main"]).is_err());
        } else {
            start(&repo.git, MAIN).unwrap();
        }
        accept(&repo.git, "a", Take::Yours).unwrap();
        assert_eq!(resume(&repo.git).unwrap(), Outcome::Done);
        assert_eq!(repo.sh(&["log", "-1", "--format=%B"]), text, "terminal: {terminal}");
    }
}

/// Starts a rebase with a list of steps, as in an editor in a terminal.
fn interactive(repo: &TestRepo, edit: &str) {
    let editor = format!("sequence.editor=sed -i '{edit}'");
    let _ = repo.git.run(&["-c", &editor, "rebase", "-i", MAIN]);
}

#[test]
fn only_a_commit_with_a_conflict_can_be_skipped() {
    let repo = conflict();
    start(&repo.git, MAIN).unwrap();
    assert!(status(&repo.git).rebase.unwrap().can_skip);
    for edit in ["1s/^pick/edit/", "1i break"] {
        let repo = clean();
        interactive(&repo, edit);
        let rebase = status(&repo.git).rebase.unwrap();
        assert!(!rebase.can_skip, "{edit}");
        repo.write("k", "edited\n");
        assert!(skip(&repo.git, &rebase).is_err());
        assert_eq!(repo.read("k"), "edited\n");
    }
}

#[test]
fn a_stop_without_a_conflict_is_no_end() {
    let repo = clean();
    interactive(&repo, "s/^pick/edit/");
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Stopped);
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Stopped);
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Done);
}

#[test]
fn does_not_skip_a_commit_that_the_user_did_not_see() {
    let repo = conflict();
    start(&repo.git, MAIN).unwrap();
    let seen = status(&repo.git).rebase.unwrap();
    accept(&repo.git, "a", Take::Yours).unwrap();
    repo.write("a", "solved\n");
    resume(&repo.git).unwrap();
    assert!(skip(&repo.git, &seen).unwrap_err().output.contains("in the meantime"));
    assert_eq!(status(&repo.git).rebase.unwrap().step, 2);
}

#[test]
fn an_old_result_does_not_fit_after_a_rebase() {
    let repo = conflict();
    repo.sh(&["reset", "-q", "--hard", "HEAD~2"]);
    let id = |git| match load(git, "a").unwrap() {
        Loaded::Merge(merge) => merge.id,
        Loaded::Notice(text) => panic!("{text}"),
    };
    start(&repo.git, MAIN).unwrap();
    let rebase = id(&repo.git);
    abort(&repo.git).unwrap();
    repo.sh(&["switch", "-q", "main"]);
    assert!(repo.git.run(&["cherry-pick", "dev"]).is_err());
    // Git has the same three versions, but now the other one is yours.
    assert_ne!(id(&repo.git), rebase);
}

#[test]
fn an_ignored_file_in_the_way_stops_the_rebase() {
    let repo = clean();
    repo.write(".git/info/exclude", "m\n");
    repo.write("m", "precious\n");
    let error = start(&repo.git, MAIN).unwrap_err();
    assert!(error.output.ends_with("\nm"), "{error}");
    assert_eq!((repo.read("m"), status(&repo.git).operation), ("precious\n".into(), Operation::None));
}
