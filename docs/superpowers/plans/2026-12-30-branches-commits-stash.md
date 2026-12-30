# Release 0.4.0 Branches, Commits, and Stash Implementation Plan

> Note: this work was planned as 0.4.0. It is a part of release 0.3.0.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Manage branches, tags, and stashes. Cherry-pick, revert, and undo a commit. Solve all their conflicts in the merge screen.

**Architecture:** The Git logic is in plain functions without a window: `src/branches.rs`, and the new modules `src/tags.rs`, `src/stash.rs`, and `src/pick.rs`. `Status` tells the window which operation is open and which files belong to it. The window gets one new tab and three new menus, and reuses the lists, the dialogs, and the merge screen.

**Tech Stack:** Rust 1.100.1 (through mise), Slint 1.19.1, Scintilla 5.6.7. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-30-branches-commits-stash-design.md`

## Decisions of this plan

The spec leaves these points open.

1. A stash is a row with the look of a folder in the existing `FileList`. So the Stash tab needs no new list.
2. The commit of a cherry-pick or a revert stages its files again, and then runs `git commit` without `--only` and without `--all`.
3. If Git has no `AUTO_MERGE` file, the app cannot tell if another program changed a file with conflicts. Git 2.34 does not write it for a stash. The app then asks before Apply in the panes, as now.
4. An upstream branch with the remote `.` is a local branch. For a push, it counts as no remote.
5. `Undo Commit` compares the hash of `HEAD` with the selected commit again, immediately before the reset.

## Global Constraints

- Windows only. The app needs Git 2.34 or later.
- `unsafe` code lives only in `src/editor.rs` and `src/win.rs`.
- Every `git` call goes through `Git`. Reads run through `App::read`. Changes run through `App::write` or `App::run_write`.
- After each question, compare `App::root()` with its value before the question.
- "No action loses work without a question before it."
- "No action changes the remote, except Push and 'Push Tag...'."
- Pass branches and tags to Git with their full names, such as `refs/heads/x`, where the command accepts them.
- The program is at most 20 MB. With a normal repository open, private memory is at most 60 MB.
- Run every command as `mise exec -- cargo ...`. Before each commit, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass.
- Window tests run on an invisible desktop, never on the screen of the user.
- End each commit message with the attribution line that the session gives.
- Do not push. Never push a tag of this repository. Tests push only to temporary repositories.

## Facts from the tests

- A stash commit has the parents `HEAD`, index, and, with unversioned files, a third commit without a parent. The third commit has only the unversioned files.
- `git stash list -z --format=%H%x1f%cd%x1f%gs` gives `On main: my work`, or `WIP on main: 2970a31 base` without a message.
- `git stash push` without changes ends without an error, and creates nothing.
- `git stash apply` with conflicts ends with code 1, and unmerged entries are in the index. Git 2.34.1 then leaves out the unversioned files.
- A cherry-pick without an effect ends with code 1. `CHERRY_PICK_HEAD` exists, there are no unmerged entries, and the index is equal to `HEAD`. A revert without an effect is the same, but without `REVERT_HEAD`.
- A failing hook also ends with code 1, but then the index is different from `HEAD`. If Git refuses a cherry-pick or a revert because of open work, it ends with code 128.
- `git commit` during a cherry-pick keeps the author of the selected commit. A file that is only marked as new does not block it.
- `.git/sequencer` exists only for several commits.
- `git branch -m new New` fails on Windows. `git branch -M new New` works.
- `git config --unset branch.<name>.merge` removes the upstream branch, and `branch.<name>.remote` stays.
- `git tag --no-sign` creates a tag also with `tag.gpgSign=true`.

## Review Focus

1. Open work of the user survives each action that Git refuses, that stops with conflicts, or that the user aborts. This includes staged files and unversioned files. Tests are in Tasks 4 to 7.
2. The repository changes while a menu or a dialog is open: a new stash moves the positions, another program commits, or the user opens another repository. Tests are in Tasks 5 and 7.
3. Names that mean two things: a tag with the name of a branch, a branch with a slash, and a rename that changes only upper or lower case. Tests are in Tasks 1 and 2.
4. A detached `HEAD`, a repository without commits, and a branch without an upstream branch: each menu entry works, or is off, or shows a clear message. Tests are in Tasks 1, 2, 5, and 7.
5. A second operation cannot start during an open one, also after a restart of the app. The window test is in Task 8.

## Files

| File | Change |
|---|---|
| `src/branches.rs` | `create` with a start, `rename`, `unmerged`, `delete`, `push_remote` |
| `src/tags.rs` (new) | `list`, `create`, `delete`, `push` |
| `src/status.rs` | `sequence`, `partly_staged`, `operation_files`, `can_solve`, `is_open` |
| `src/commit.rs` | `commit_operation` |
| `src/stash.rs` (new) | `list`, `files`, `push`, `apply`, `drop` |
| `src/pick.rs` (new) | `cherry_pick`, `revert`, `abort`, `undo` |
| `src/log.rs` | `changes`, taken out of `details` |
| `src/app.rs` | A generic `run_write`, a dialog with a checkbox, two new slots |
| `src/app/log_panel.rs` | Tags in the branch list, and the menus of a branch, a tag, and a commit |
| `src/app/ref_actions.rs` (new) | The dialogs and commands of these menus |
| `src/app/stash_tab.rs` (new) | The state of the Stash tab |
| `src/app/{commit_tab,merge_view,view}.rs` | Operations other than a merge |
| `ui/{main,log,files,commit,dialog}.slint` | The tab, the menus, and the checkbox |
| `tests/suite/{tags,stash,pick}.rs` (new), `tests/suite/{branches,status,commit}.rs` | Tests |

---

### Task 1: Branches in the data

**Files:** Modify `src/branches.rs`, `src/app/branch_menu.rs` (only the call of `create`). Test: `tests/suite/branches.rs`.

**Interfaces:**
- Changes: `branches::create(git: &Git, name: &str, start: Option<&str>) -> Result<(), GitError>`. Without a start, the command stays as now, because `HEAD` does not exist in an empty repository.
- Produces: `branches::rename(git: &Git, old: &str, new: &str) -> Result<(), GitError>`.
- Produces: `branches::unmerged(git: &Git, name: &str) -> Result<usize, GitError>`. It counts the commits that are not in `HEAD`. If the upstream branch contains all of them, the result is 0.
- Produces: `branches::delete(git: &Git, name: &str) -> Result<(), GitError>`.
- Produces: `branches::push_remote(git: &Git) -> Result<String, GitError>`, and `pub(crate) fn run_remote` with its present signature.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn creates_a_branch_at_an_old_commit() {
    let repo = two_branches();
    let first = repo.sh(&["rev-list", "--max-parents=0", "HEAD"]);
    create(&repo.git, "old", Some(&first)).unwrap();
    assert_eq!(repo.sh(&["branch", "--show-current"]), "old");
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), first);
}

#[test]
fn a_branch_from_a_remote_branch_has_no_upstream() {
    let (_dir, _path, repo) = remote();
    create(&repo.git, "mine", Some("refs/remotes/origin/main")).unwrap();
    assert!(repo.git.run(&["rev-parse", "--verify", "--quiet", "@{upstream}"]).is_err());
}

#[test]
fn a_renamed_branch_goes_to_its_old_remote() {
    let (_dir, path, repo) = remote();
    repo.sh(&["remote", "add", "fork", path.to_str().unwrap()]);
    create(&repo.git, "f", None).unwrap();
    repo.sh(&["push", "-q", "-u", "fork", "f"]);
    rename(&repo.git, "f", "feature/g").unwrap();
    assert_eq!(push_remote(&repo.git).unwrap(), "fork");
    push(&repo.git, &Cancel::default()).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "--abbrev-ref", "@{upstream}"]), "fork/feature/g");
}

#[test]
fn renames_only_upper_and_lower_case() {
    let repo = two_branches();
    create(&repo.git, "new", None).unwrap();
    rename(&repo.git, "new", "New").unwrap();
    assert_eq!(repo.sh(&["branch", "--show-current"]), "New");
}

#[test]
fn a_rename_does_not_replace_a_branch() {
    let repo = two_branches();
    create(&repo.git, "x", None).unwrap();
    assert!(rename(&repo.git, "x", "main").is_err());
}
```

Also add these tests, with the assertions in their names:
- `counts_commits_that_only_a_branch_has`: a branch with 2 own commits gives 2, a merged branch gives 0, and a branch that is pushed to its upstream branch gives 0.
- `deletes_a_branch_with_the_name_of_a_tag`: the tag `v1` and the branch `v1` exist. After `delete(&repo.git, "v1")`, the tag still exists.
- `a_local_upstream_is_no_remote`: with `branch.main.remote` set to `.` and one remote `origin`, `push_remote` gives `origin`.

- [ ] **Step 2: Run the tests**

Run: `mise exec -- cargo test --test suite branches`
Expected: the build fails, because `rename` does not exist.

- [ ] **Step 3: Implement**

- `create` with a start: `git switch --quiet --no-track -c <name> <start>`.
- `rename`: `git branch -m <old> <new>`. If the names are equal in lower case, use `-M`. If `git config --get branch.<new>.merge` then succeeds, unset this value.
- `unmerged`: `git rev-list --count refs/heads/<name> --not HEAD`. If the result is not 0 and `git rev-list --count refs/heads/<name> --not <name>@{upstream}` gives 0, return 0.
- `delete`: `git branch -D <name>`.
- `push_remote`: the value of `branch.<current>.remote` except `.`, then the only remote, then `origin`. Keep the two error texts of `push`. `push` calls this function.

- [ ] **Step 4: Run the tests**

Run: `mise exec -- cargo test --test suite branches`
Expected: PASS, also all earlier tests in this file.

- [ ] **Step 5: Commit**

`git commit -m "feat: rename and delete branches, and start one from a commit"`

---

### Task 2: Tags in the data

**Files:** Create `src/tags.rs`, `tests/suite/tags.rs`. Modify `src/lib.rs`, `tests/suite/main.rs`.

**Interfaces:**
- Consumes: `branches::{push_remote, run_remote}`.
- Produces: `tags::list(git: &Git) -> Result<Vec<String>, GitError>`, with the newest tag first.
- Produces: `tags::create(git: &Git, name: &str, commit: &str)`, `tags::delete(git: &Git, name: &str)`, and `tags::push(git: &Git, name: &str, remote: &str, cancel: &Cancel)`. Each returns `Result<(), GitError>`.

- [ ] **Step 1: Write the failing tests**

- `lists_the_newest_tag_first`: two commits with the dates 2026-01-01 and 2026-02-01 (set `GIT_COMMITTER_DATE` with `Git::with_env`), the tags `a` and `b`. `list` gives `["b", "a"]`.
- `creates_a_tag_without_a_message`: with `tag.gpgSign=true`, `git cat-file -t refs/tags/v1` gives `commit`.
- `refuses_an_existing_tag`: a second `create` of `v1` at another commit is an error, and the tag does not move.
- `pushes_one_tag`: with the branch `v1` and the tags `v1` and `v2`, `push` of `v1` creates only `refs/tags/v1` on the remote. The remote has no branch `v1`.
- `deletes_a_tag_and_keeps_the_branch`: the branch `v1` still exists after `delete` of the tag `v1`.
- `an_empty_repository_has_no_tags`: `list` gives an empty list.

- [ ] **Step 2: Run the tests**

Run: `mise exec -- cargo test --test suite tags`
Expected: the build fails, because the module `tags` does not exist.

- [ ] **Step 3: Implement**

| Function | Command |
|---|---|
| `list` | `git for-each-ref --sort=-creatordate --format=%(refname) refs/tags`, without the prefix |
| `create` | `git tag --no-sign -- <name> <commit>` |
| `delete` | `git tag -d -- <name>` |
| `push` | `git push <remote> refs/tags/<name>` through `run_remote` |

- [ ] **Step 4: Run the tests**

Run: `mise exec -- cargo test --test suite tags`
Expected: PASS.

- [ ] **Step 5: Commit**

`git commit -m "feat: list, create, push, and delete tags"`

---

### Task 3: Menus of a branch, a tag, and a commit

**Files:** Create `src/app/ref_actions.rs`. Modify `src/app.rs`, `src/app/log_panel.rs`, `src/app/branch_menu.rs`, `ui/log.slint`, `ui/main.slint`. Test: unit tests in `src/app/log_panel.rs`.

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces: `enum Target { All, Branch(Branch), Tag(String) }` with `fn scope(&self) -> Scope`. In `LogPanel`, `targets: Vec<Option<Target>>` replaces `scopes`.
- Produces: `fn ref_rows(branches: &[Branch], tags: &[String]) -> Vec<(BranchRow, Option<Target>)>`.
- Produces: `fn commit_commands(commit: &Commit, open: bool) -> Vec<(&'static str, bool)>`. `open` is true during an open operation. This task adds only "New Branch..." and "New Tag...". Task 7 adds the others.
- Produces: `App::run_write<T: Send + 'static>(…) -> Option<Result<T, GitError>>`. All present calls stay as they are.
- Produces in Slint: `callback commit-menu(int, length, length)` and `callback ref-menu(int, length, length)`.

- [ ] **Step 1: Write the failing unit test**

```rust
#[test]
fn tags_are_the_last_group() {
    let main = Branch { name: "main".into(), remote: None, current: true };
    let rows = ref_rows(&[main], &["v2".into(), "v1".into()]);
    let texts: Vec<_> = rows.iter().map(|(row, target)| (row.text.as_str(), row.header, target.is_some())).collect();
    assert_eq!(
        texts,
        [
            ("All", false, true),
            ("Local", true, false),
            ("main", false, true),
            ("Tags", true, false),
            ("v2", false, true),
            ("v1", false, true),
        ]
    );
    assert_eq!(rows[4].1.as_ref().unwrap().scope(), Scope::Ref("refs/tags/v2".into()));
}
```

Also test that `ref_rows` without tags has no "Tags" header.

- [ ] **Step 2: Run the test**

Run: `mise exec -- cargo test --lib tags_are_the_last_group`
Expected: the build fails, because `ref_rows` does not exist.

- [ ] **Step 3: Implement the lists and the callbacks**

- `refresh_branches` reads branches and tags in one job of `Slot::Branches`.
- The rows of commits and branches get the `pointer-event` of `FileList`: a press of any button selects the row, and the release of the right button opens the menu. A right-click on a branch does not change the log. It only opens the menu.
- The menu keeps the commit, the branch, or the tag that it was opened for, and not its row.

- [ ] **Step 4: Implement the menus in `ref_actions.rs`**

| Menu | Entries |
|---|---|
| Local branch | Switch, New Branch..., Rename..., Delete... |
| Remote branch | Switch, New Branch... |
| Tag | New Branch..., Push Tag..., Delete Tag... |
| Commit | New Branch..., New Tag... |

"Switch" and "Delete..." are off for the current branch. During a running command, all entries are off.

Texts of the dialogs:

| Action | Heading | Text | Button |
|---|---|---|---|
| New Branch | New Branch | `The branch starts at <short hash or name>.` | Create |
| New Tag | New Tag | `The tag marks <short hash> <subject>.` | Create |
| Rename | Rename Branch | `This changes only your local branch.` With an upstream branch: `This changes only your local branch. The next push creates the new name on <remote>.` | Rename |
| Delete, with own commits | `Delete <name>?` | `<n> commits are not in <current>. If no other branch or tag has them, you lose them.` With one commit: `1 commit is not in ...` | Delete Anyway |
| Push Tag | `Push the tag <name>?` | `This sends the tag to <remote>. Other people can see it, and it can start a release.` | Push |
| Delete Tag | `Delete the tag <name>?` | `This deletes only your local tag. If the tag is on the remote, the next fetch brings it back.` | Delete |

- The dialogs with a name repeat after an error of Git, as `new_branch` does now. Use that loop for all three: `async fn ask_name(self: Rc<Self>, heading, text, action, start: String, job: impl Fn(&Git, String) -> Result<(), GitError> + Clone + Send + 'static)`.
- After a rename, a log that shows the old branch shows the new one. After a delete, the present code goes back to "All".
- "Push Tag..." can be canceled, so add its title to the list in `run_write`.

- [ ] **Step 5: Run all checks**

Run: `mise exec -- cargo test`, and then `mise exec -- cargo clippy --all-targets -- -D warnings`
Expected: PASS, and no warning.

- [ ] **Step 6: Window test**

On an invisible desktop: create a branch from an old commit, rename it, switch back, and delete it with and without own commits. Create a tag, click it, push it to a temporary remote, and delete it. Enter a name that exists, and read the error in the dialog.
Expected: `git branch` and `git tag` show each result, and the log shows the new label.

- [ ] **Step 7: Commit**

`git commit -m "feat: add menus for commits, branches, and tags"`

---

### Task 4: Operations in the status and in the commit

**Files:** Modify `src/status.rs`, `src/commit.rs`, `src/app/commit_tab.rs`, `src/app/files_tab.rs`, `src/app/view.rs`, `src/app/merge_view.rs`, `ui/commit.slint`. Create `src/pick.rs` with `abort` only, and `tests/suite/pick.rs`. Test: `tests/suite/{status,commit,pick}.rs`, unit tests in `src/app/commit_tab.rs`.

**Interfaces:**
- Produces: `Status::sequence: bool`. If `.git/sequencer` exists, it is true.
- Produces: `Status::partly_staged: Vec<String>`. These are files with a staged version that differs from `HEAD` and from the file on disk.
- Produces: `Status::operation_files: HashSet<String>`. During a cherry-pick or a revert, these are the staged files and the files that the selected commit changes. In all other cases, it is empty.
- Produces: `Status::has_conflicts(&self) -> bool`, and `Status::is_open(&self) -> bool`, which is true for an operation or for conflicts.
- Produces: `Status::can_solve(&self) -> bool`: no rebase and no sequence.
- Produces: `commit::commit_operation(git: &Git, paths: &[&str], message: &str) -> Result<(), GitError>`.
- Produces: `pick::abort(git: &Git, operation: &Operation) -> Result<(), GitError>`.
- Changes: `App::in_merge` becomes `App::can_solve`.

- [ ] **Step 1: Write the failing tests**

Add this helper to `tests/suite/common.rs`:

```rust
    /// A change of the file `a` on `side`, and another one on `main`. The file `b` is equal on both.
    pub fn two_sides() -> TestRepo {
        let repo = TestRepo::new();
        repo.commit_files("base", &[("a", "base\n"), ("b", "b\n")]);
        repo.sh(&["switch", "-q", "-c", "side"]);
        repo.commit_files("side", &[("a", "side\n"), ("b", "b\n")]);
        repo.sh(&["switch", "-q", "main"]);
        repo.commit_files("main", &[("a", "main\n"), ("b", "b\n")]);
        repo
    }
```

```rust
#[test]
fn commits_a_solved_cherry_pick() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.sh(&["commit", "-q", "--amend", "--no-edit", "--author", "Ann <ann@example.invalid>"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.write("b", "open work\n");
    assert!(repo.git.run(&["cherry-pick", "side"]).is_err());
    let status = load(&repo.git).unwrap();
    assert_eq!(status.operation_files, HashSet::from(["a".to_string()]));
    merge::accept(&repo.git, "a", Take::Theirs).unwrap();
    repo.write("a", "edited after it was solved\n");
    commit_operation(&repo.git, &["a"], "picked").unwrap();
    assert_eq!(repo.sh(&["show", "HEAD:a"]), "edited after it was solved");
    assert_eq!(repo.sh(&["log", "-1", "--format=%an %cn %s"]), "Ann Test picked");
    assert_eq!(repo.sh(&["status", "--porcelain"]), " M b");
}
```

Also add these tests:
- `accept_yours_keeps_the_file_in_the_operation`: after `accept` with `Take::Yours`, `operation_files` still has `a`. An edit after it goes into the commit.
- `an_abort_keeps_other_work`: with an open change in `b` and a new unversioned file `n`, a cherry-pick and a revert stop with conflicts. After `pick::abort`, `a` is `main`, and `b` and `n` have the open work.
- `several_commits_are_a_sequence`: `git cherry-pick side~1 side` with a conflict in the first one gives `sequence == true` and `can_solve() == false`.
- `finds_partly_staged_files`: a staged `b`, edited again, is in `partly_staged`. A staged file without another edit is not.
- `conflicts_of_a_stash_can_be_solved`: after `git stash apply` with a conflict, `operation` is `None`, and `can_solve()` and `is_open()` are true.
- Unit test for `banner`: one case for each operation, with and without conflicts, with a sequence, and for a cherry-pick without any change left.

- [ ] **Step 2: Run the tests**

Run: `mise exec -- cargo test --test suite`
Expected: the build fails, because `commit_operation` does not exist.

- [ ] **Step 3: Implement the data part**

- `status::parse` fills `partly_staged` from the two letters of the status: the first one is not `.`, and the second one is not `.`. Conflicted files do not count.
- The changed files of the selected commit come from `git diff-tree -r --name-only --no-commit-id -z -m --first-parent --root <CHERRY_PICK_HEAD or REVERT_HEAD>`.
- `commit_operation`: `git add --all` for the paths that exist on disk or in the index, and then `git commit --quiet -m <message>`.
- `abort`: `git merge --abort`, `git cherry-pick --abort`, or `git revert --abort`. `merge::abort` goes away.

- [ ] **Step 4: Implement the window part**

- `active_checks`: during a cherry-pick or a revert, only the files in `operation_files` are checked. The checks are locked, as during a merge.
- `load_view`, `commands`, and `files_tab` use `can_solve()` in place of `in_merge()`.
- The prepared message appears and disappears for a cherry-pick and a revert as for a merge.
- "Abort Merge" becomes "Abort" with the name of the operation: "Abort Cherry-Pick", "Abort Revert".
- If the conflicts have no operation, `accept` asks one question in place of `can_replace_file`: heading `Replace the file?`, text `<path>\n\nThis keeps only one version of the file. The other version can be the only copy.`, button `Replace`.

Banner texts:

| State | Text |
|---|---|
| No operation, conflicts | Some files have conflicts. Select each file under Conflicts, and solve it. |
| Cherry-pick, conflicts | A cherry-pick is in progress. Select each file under Conflicts, and solve it. |
| Cherry-pick, solved | A cherry-pick is in progress. The commit contains only its files. |
| Cherry-pick, nothing left | A cherry-pick is in progress, but no change is left. Abort it. |
| Revert | The same three texts with "A revert" |
| Sequence, rebase | The present texts with "Finish it in a terminal." |

- [ ] **Step 5: Run all checks**

Run: `mise exec -- cargo test`, and then clippy.
Expected: PASS, and no warning.

- [ ] **Step 6: Window test**

Start a cherry-pick and a revert with conflicts with Git, not with the app. In the app: solve one in the panes and commit it, abort the other one, and restart the app during a third one.
Expected: the panes, the locked checks, the message, and the banner are right in each case. An open change in another file stays.

- [ ] **Step 7: Commit**

`git commit -m "feat: solve the conflicts of a cherry-pick, a revert, and a stash"`

---

### Task 5: Stash in the data

**Files:** Create `src/stash.rs`, `tests/suite/stash.rs`. Modify `src/log.rs`, `src/lib.rs`, `tests/suite/main.rs`.

**Interfaces:**
- Consumes: `Status::entries` and `Status::is_open`.
- Produces: `log::changes(git: &Git, parent: Option<&str>, hash: &str) -> Result<Vec<Change>, GitError>`, taken out of `log::details`.
- Produces: `#[derive(Clone, Debug, PartialEq)] pub struct Stash { pub hash: String, pub message: String, pub date: String }`.
- Produces: `pub struct File { pub commit: String, pub parent: Option<String>, pub change: Change }`.
- Produces: `stash::list(git: &Git) -> Result<Vec<Stash>, GitError>` and `stash::files(git: &Git, hash: &str) -> Result<Vec<File>, GitError>`.
- Produces: `stash::push(git: &Git, message: &str, unversioned: bool) -> Result<bool, GitError>`. If Git had nothing to stash, it returns false.
- Produces: `stash::apply(git: &Git, hash: &str) -> Result<bool, GitError>`. If there are conflicts, it returns true.
- Produces: `stash::drop(git: &Git, hash: &str) -> Result<(), GitError>`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn does_not_apply_over_open_work() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    assert!(push(&repo.git, "my work", true).unwrap());
    repo.write("a", "open work\n");
    repo.sh(&["add", "a"]);
    let hash = list(&repo.git).unwrap()[0].hash.clone();
    let error = apply(&repo.git, &hash).unwrap_err();
    assert!(error.output.contains('a'));
    assert_eq!(repo.read("a"), "open work\n");
    assert_eq!(repo.sh(&["status", "--porcelain"]), "M  a");
}

#[test]
fn restores_new_files_also_with_conflicts() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    repo.write("dir/n [1].txt", "new\n");
    push(&repo.git, "", true).unwrap();
    repo.write("a", "other\n");
    repo.commit_all("other");
    let hash = list(&repo.git).unwrap()[0].hash.clone();
    assert!(apply(&repo.git, &hash).unwrap());
    assert_eq!(repo.read("dir/n [1].txt"), "new\n");
    assert_eq!(list(&repo.git).unwrap().len(), 1);
}
```

Also add these tests:
- `lists_messages_without_the_branch`: the message `fix: a bug` on the branch `feature/x` appears as `fix: a bug`. A stash without a message starts with `WIP on`.
- `lists_changed_and_new_files`: a changed, a deleted, a renamed, and an unversioned file. The unversioned one has the status `A` and no parent.
- `nothing_to_stash`: `push` returns false without changes, and also with only an unversioned file and `unversioned == false`. An older stash stays the only one.
- `leaves_new_files_on_disk`: with `unversioned == false`, the new file stays.
- `does_not_replace_a_new_file`: an unversioned file of the stash exists on disk. `apply` is an error that names it, and no other file changes.
- `uses_the_hash_and_not_the_position`: two stashes, and then a third one by `git stash push`. `drop` of the hash of the first one removes only this one. A second `drop` of it is an error.
- `applies_next_to_other_work`: the stash has only `a`, and an open change in `b` stays.
- `an_empty_repository_has_no_stashes`: `list` gives an empty list, and `push` is an error with the text of Git.

- [ ] **Step 2: Run the tests**

Run: `mise exec -- cargo test --test suite stash`
Expected: the build fails, because the module `stash` does not exist.

- [ ] **Step 3: Implement**

- `list`: `git stash list -z --format=%H%x1f%cd%x1f%gs` with the date format of the log. If the text starts with `On `, remove it up to the first `: `.
- `files`: `changes(<hash>^1, <hash>)`, and with a third parent also `changes(None, <hash>^3)`.
- `push`: compare `git rev-parse --verify --quiet refs/stash` before and after `git stash push --quiet [--include-untracked] [-m <message>]`.
- `apply`, in this order:
  1. Read the status. If `is_open()`, return an error.
  2. Compare the entries of the status with the old and new names in the stash. Upper and lower case are equal. If one matches, return the error `These files have open changes:` with the names.
  3. If a file of the third parent exists on disk, return the error `These files already exist:` with the names.
  4. Run `git stash apply --quiet <hash>`.
  5. After an error with unmerged entries, restore each missing file of the third parent with `git restore --source=<hash>^3 --worktree`, and return true.
- `drop`: find the hash in `list`, and run `git stash drop --quiet stash@{<position>}`. If the hash is gone, return the error `This stash does not exist anymore.`

- [ ] **Step 4: Run the tests with both Git versions**

Run: `mise exec -- cargo test --test suite stash`, and then the same tests with Git 2.34.1 first in `PATH`.
Expected: PASS with both.

- [ ] **Step 5: Commit**

`git commit -m "feat: stash, list, apply, and drop"`

---

### Task 6: Stash tab

**Files:** Create `src/app/stash_tab.rs`. Modify `src/app.rs`, `src/app/commit_tab.rs`, `ui/main.slint`, `ui/files.slint`, `ui/commit.slint`, `ui/dialog.slint`. Test: unit tests in `src/app/stash_tab.rs`.

**Interfaces:**
- Consumes: Task 5, and `run_write<T>` from Task 3.
- Produces: `Slot::Stashes`, `Slot::StashFiles`, and 11 entries in `reads`.
- Produces: `fn stash_rows(stashes: &[Stash], open: Option<(&str, &[File])>) -> Vec<FileRow>`. A stash has `folder: true`, the depth 0, and its date as `detail`. A file has the depth 1 and its complete path as the name.
- Produces: `App::dialog_with_option(&self, heading: &str, text: &str, action: &str, input: (&str, &str), option: &str) -> Option<(String, bool)>`. The checkbox starts on.
- Produces in Slint: `StashTab` with `callback stash()`, `select`, `fold`, and `context`.

- [ ] **Step 1: Write the failing unit test**

`only_the_open_stash_shows_its_files`: two stashes, the second one is open with the files `a.txt` and `src/b.rs`. The rows are `["one", "two", "a.txt", "src/b.rs"]` with the depths `[0, 0, 1, 1]`, and `open` is true only for "two".

- [ ] **Step 2: Run the test**

Run: `mise exec -- cargo test --lib only_the_open_stash_shows_its_files`
Expected: the build fails, because `stash_rows` does not exist.

- [ ] **Step 3: Implement**

- The list loads with each refresh. The app finds the open stash again by its hash. If it is gone, no stash is open.
- A click on a file opens `View::Commit` with the `commit`, the `parent`, and the `change` of the `File`.
- The menu opens only on a stash, and has "Apply" and "Drop...". Both are off during a running command, and also with `Status::is_open()`.
- "Stash Changes..." is a button above the list, and the last entry in the menu of a file in the Commit tab. It is off without entries, during a running command, and with `Status::is_open()`.

| Dialog | Heading | Text | Button |
|---|---|---|---|
| Stash | Stash Changes | `This stashes all open changes, also files that are not checked.` | Stash |
| Nothing to stash | Nothing to stash | `Only unversioned files are open. Turn on "Include unversioned files".` | |
| Conflicts after Apply | The stash has conflicts | `Solve them in the Commit tab. The stash stays in the list until you drop it.` | |
| Drop | `Drop the stash <message>?` | `This deletes the stash. You cannot undo it.` | Drop |

- After Apply with conflicts, the app shows the Commit tab.
- Without stashes, the tab shows `No stashes.`

- [ ] **Step 4: Run all checks**

Run: `mise exec -- cargo test`, and then clippy.
Expected: PASS, and no warning.

- [ ] **Step 5: Window test**

Stash with and without unversioned files, open a stash, look at a changed file and a new file, apply it, and drop it. Apply another one with a conflict, solve it, and commit. Add a stash with Git while the menu is open, and then select "Drop...".
Expected: the right stash is gone, and `git stash list` and the files on disk are right after each step.

- [ ] **Step 6: Commit**

`git commit -m "feat: add the Stash tab"`

---

### Task 7: Cherry-pick, revert, and undo

**Files:** Modify `src/pick.rs`, `src/app/log_panel.rs`, `src/app/ref_actions.rs`, `src/app/commit_tab.rs`. Test: `tests/suite/pick.rs`, unit tests in `src/app/log_panel.rs`.

**Interfaces:**
- Consumes: `Status::{partly_staged, is_open}`, `pick::abort`, `commit_commands`.
- Produces: `#[derive(Debug, PartialEq)] pub enum Outcome { Done, Conflicts, Nothing }`.
- Produces: `pick::cherry_pick(git: &Git, hash: &str) -> Result<Outcome, GitError>` and `pick::revert(git: &Git, hash: &str) -> Result<Outcome, GitError>`.
- Produces: `pick::undo(git: &Git, hash: &str) -> Result<String, GitError>`. It returns the complete message of the commit.
- Produces: `fn joined_message(typed: &str, old: &str) -> String` in `commit_tab.rs`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_new_file_stays_new_after_a_cherry_pick() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "side"]);
    repo.write("c", "c\n");
    repo.commit_all("add c");
    repo.sh(&["switch", "-q", "main"]);
    repo.write("new", "new\n");
    repo.sh(&["add", "new"]);
    assert_eq!(cherry_pick(&repo.git, &repo.sh(&["rev-parse", "side"])).unwrap(), Outcome::Done);
    assert_eq!(repo.sh(&["log", "-1", "--format=%s"]), "add c");
    assert_eq!(repo.sh(&["show", "--format=", "--name-only", "HEAD"]), "c");
    assert_eq!(repo.sh(&["status", "--porcelain"]), " A new");
}
```

Also add these tests:
- `a_partly_staged_file_stops_the_action`: the error names the file. The staged version and the version on disk are unchanged.
- `stops_with_conflicts`: both actions return `Conflicts`. A staged new file is still on disk, also after an abort.
- `nothing_to_do`: a second cherry-pick of the same commit returns `Nothing`, and so does a second revert. After it, no operation is open, and an open change in `b` stays.
- `a_refused_action_keeps_the_new_files`: an open change in `a` stops the action with the text of Git. A staged new file is still marked as new.
- `a_failing_hook_keeps_the_operation_open`: a `commit-msg` hook fails after a solved conflict. `commit_operation` gives the text of the hook, and the operation stays open.
- `undoes_the_last_commit`: a commit changes `a`, adds `n`, and deletes `b`. After `undo`, the message comes back complete with its second paragraph. `HEAD` is the parent, and the status is `M  a`, `D  b`, `A  n`.
- `does_not_undo_a_pushed_commit`: the commit is only on `origin/other`. `undo` is an error, and `HEAD` stays.
- `does_not_undo_another_commit`: if `hash` is not `HEAD`, `undo` is an error.
- `undo_on_a_detached_head`: it works, and `HEAD` stays detached.
- Unit test `commands_of_a_commit`: the five entries for a normal last commit, an older commit, a merge, a first commit, and an open operation.
- Unit test `joined_message`: `("", "old")` gives `old`, and `("typed", "old")` gives `typed\n\nold`.

- [ ] **Step 2: Run the tests**

Run: `mise exec -- cargo test --test suite pick`
Expected: the build fails, because `cherry_pick` does not exist.

- [ ] **Step 3: Implement the data part**

`cherry_pick` and `revert` share one function:

1. Read the status. If `is_open()`, return an error. If `partly_staged` is not empty, return the error `These files are partly staged. Commit them, or unstage them in the other program:` with the names.
2. Remember the entries with the kind `Added`. If the index is different from `HEAD`, run `git reset --quiet`.
3. Run `git cherry-pick <hash>`, or `git revert --no-edit <hash>`, with `run_codes(…, 0..=1)`. An error is then a refused action, and the app shows the text of Git.
4. Look at the result, in this order:
   - Unmerged entries: `Conflicts`.
   - `HEAD` is a new commit: `Done`.
   - The index is equal to `HEAD`: if `CHERRY_PICK_HEAD` exists, abort. Return `Nothing`.
   - All other cases: the error `Git did not create the commit. A hook can be the reason. Commit it in the Commit tab.` The operation stays open.
5. In all cases without an open operation, also after an error, run `git add --intent-to-add` for the remembered files.

`undo`:

1. If `git rev-parse HEAD` is not `hash`, return the error `This is not the last commit anymore.`
2. If `git for-each-ref --contains <hash> refs/remotes` is not empty, return the error `A remote branch already contains this commit. Use Revert Commit.`
3. Read `git log -1 --format=%B <hash>`, and run `git reset --quiet --soft <hash>^`.

- [ ] **Step 4: Implement the window part**

- The menu gets "Cherry-Pick", "Revert Commit", and "Undo Commit" with the rules of the spec. The last commit is the one with a label of the kind `Head`.
- `Nothing` shows the dialog `Nothing to cherry-pick` with `<branch> already contains these changes.`, or `Nothing to revert` with `<branch> does not contain these changes anymore.`
- `Conflicts` shows the Commit tab.
- Before `undo`, turn Amend off. After it, put `joined_message` into the message box.

- [ ] **Step 5: Run all checks**

Run: `mise exec -- cargo test`, and then clippy.
Expected: PASS, and no warning.

- [ ] **Step 6: Window test**

Cherry-pick from another branch, revert it, undo the revert, and commit it again with the same message. Cherry-pick with a conflict, solve it, and commit it. Try each action with an open change in the same file.
Expected: `git log` shows each result, and the open work is unchanged.

- [ ] **Step 7: Commit**

`git commit -m "feat: cherry-pick, revert, and undo a commit"`

---

### Task 8: Complete test and documents

**Files:** Modify `README.md`, `docs/roadmap.md`, `docs/manual-checklist.md`, `docs/superpowers/specs/2026-12-30-branches-commits-stash-design.md`. Create `docs/images/stash.png`.

- [ ] **Step 1: Window tests with the release build**

Run the scripts of Tasks 3, 4, 6, and 7 with the release build. Also run the earlier scripts for the log, the history, Annotate, and the merge. Test in addition:
- Restart the app during a cherry-pick with conflicts: "Cherry-Pick", "Revert Commit", "Undo Commit", "Stash Changes...", and "Apply" are off.
- Open another repository while the Rename dialog waits: nothing changes in the second repository.
- A repository without commits and a detached `HEAD`: all menus open, and no entry fails without a message.

Expected: 0 failures.

- [ ] **Step 2: Measure**

- Size of the program: at most 20 MB. Private memory with a normal repository: at most 60 MB.
- A repository with 1,000 tags: the time until the log is there is at most 100 ms longer than without tags.

- [ ] **Step 3: Run the suite with Git 2.34.1**

Expected: PASS.

- [ ] **Step 4: Write the documents**

- README: add the new features to the list, and a short section "Branches, commits, and stash" with one picture. The picture has no private name or path.
- Roadmap: tick the items of 0.4.0.
- Checklist: add the steps that need a person, such as a push of a tag to a real remote.
- Spec: write the decisions of this plan and all differences into it.

- [ ] **Step 5: Commit**

`git commit -m "docs: describe branches, tags, the stash, and the actions on a commit"`

## After the last task

One fresh reviewer checks the complete branch, with the section "Review Focus". Then fix the findings with a failing test first. The merge into `main`, the version number, the tag, and each push stay decisions of the owner.
