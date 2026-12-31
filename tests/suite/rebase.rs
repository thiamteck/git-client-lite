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
    let step = |step, subject: &str| Some(status::Rebase { step, total: 3, subject: subject.into() });
    assert_eq!(now.rebase, step(1, "dev 1"));
    assert_eq!(resume(&repo.git).unwrap_err().output, "Solve all conflicts first.");

    // The user edits the file again after the solution, and changes one more file.
    accept(&repo.git, "a", Take::Yours).unwrap();
    repo.write("a", "solved\n");
    repo.write("m", "also\n");
    assert_eq!(resume(&repo.git).unwrap(), Outcome::Stopped);
    assert_eq!(repo.sh(&["show", "HEAD:a", "HEAD:m"]), "solved\nalso");
    assert_eq!(status(&repo.git).rebase, step(2, "dev 2"));

    assert_eq!(skip(&repo.git).unwrap(), Outcome::Done);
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
