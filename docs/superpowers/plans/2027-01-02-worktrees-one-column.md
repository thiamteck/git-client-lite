# Worktrees and a one-column diff: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user creates, opens, and deletes worktrees in the app, and reads and edits a diff in one column.

**Architecture:** The new file `worktrees.rs` runs `git worktree` and finds what a delete loses. `Git` learns the folder that all worktrees share, and `notes.rs` keeps the shared values there. The one-column view is the right pane of today's diff. The left pane stays loaded but has no width, and the old lines are annotations of Scintilla in the right pane.

**Tech stack:** Rust 1.100.1, Slint 1.19.1, Scintilla 5.6.7, the installed Git.

**Spec:** `docs/superpowers/specs/2027-01-02-worktrees-one-column-design.md`

## Global constraints

- Git 2.34 or newer. No new dependency. `git worktree list -z` needs Git 2.36, so do not use it.
- The program stays below 15 MB, and close to 15 MB of private memory with a small repository.
- The app never runs `git worktree` with `--force`.
- The default is two columns. With it, no pixel of a diff changes.
- All texts follow the simple-english rules.
- Build and test: `mise exec -- cargo test -j 4`. Each task ends with `cargo clippy --all-targets --locked -- -D warnings` and `cargo fmt --check`.
- Window tests run only through `tests/window/run.ps1`, at most four at a time, and not beside the suite. A test that opens a second window stops that process too, by its parent process ID.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed.

## Review focus

1. A delete of a worktree with `status.showUntrackedFiles=no`, a new file, and an ignored `.env`. Git alone deletes both without a word. The app refuses for the first one, and asks for the second one. Task 2.
2. A file that appears in the worktree between the question and the delete. Nothing is deleted. Task 2.
3. A force push from a new worktree to a branch that only the main folder protects. It is off. Task 1.
4. An edit, Undo, and a save in one column, directly below and above an old line, and in line 1. The file has no old line in it, and its line ends stay. Tasks 4 and 5.
5. A checkbox, an arrow, and Ctrl+Space in one column, for a deleted block between two other blocks. Each works on the block that the user sees. Tasks 4 and 5.

---

### Task 1: Values that all worktrees share

**Files:** modify `src/git.rs`, `src/notes.rs`. Test: `tests/suite/notes.rs`, `tests/suite/common.rs`.

**Interfaces, produces:**

```rust
// git.rs. `open` reads it with `--path-format=absolute --git-common-dir`, in the same command as today.
impl Git { pub fn common_path(&self, name: &str) -> PathBuf; }     // a file that belongs to all worktrees
// notes.rs: `load` and `save` keep their signatures
// common.rs
impl TestRepo { pub fn worktree(&self, branch: &str) -> TestRepo; }  // a linked worktree with a new branch
```

In the main folder, both paths are the same file, and its format does not change. In a linked worktree, `load` takes the changelists from the own file, and `stars`, `protected`, and `sign_off` from the shared file. Own values of an older version count only where the shared file has none. In a linked worktree, `save` writes the shared values into the shared file, and keeps the changelists of that file. The own file gets only the changelists.

- [ ] Write the suite test `worktrees_share_values`. Save a star, `protected=dev`, and the sign-off line in the main folder: the worktree loads them. Change all three in the worktree: the main folder loads them, and its changelists are the same as before. A changelist of the worktree is not in the main folder.
- [ ] Write the suite test `values_of_an_older_version`. The own file of the worktree has a star, `protected=old`, and `sign_off=true`, and there is no shared file: `load` returns them. With `protected=` in the shared file, `protected` is empty. After one `save`, the own file has only changelists. After `sign_off` is set to false in the worktree, it stays false.
- [ ] Write the suite test `a_worktree_protects_the_same_branches`: with `protected=dev` in the main folder, `push::outgoing` in a worktree on `dev` is protected. If a folder has the name of the shared file, it returns an error.
- [ ] Run them. Expected: they do not compile. Implement. Run the suite. Expected: all pass, with Git 2.34.1 and 2.56.1 too.
- [ ] Write the suite test `the_app_works_in_a_worktree`: a commit of one block, a patch, an entry in `.git/info/exclude`, a merge with a conflict, and a rebase in a linked worktree. Each gives the same result as in a main folder. Fix each difference, and write it into the ledger.
- [ ] Commit: `feat: share favorites and protected branches between worktrees`.

### Task 2: Worktrees, without a window

**Files:** create `src/worktrees.rs`, `tests/suite/worktrees.rs`. Modify `src/lib.rs`, `src/branches.rs`, `tests/suite/main.rs`. `repository.rs`: make the check for the name of a new folder usable for both.

**Interfaces, produces:**

```rust
// worktrees.rs
pub struct Worktree {
    pub folder: PathBuf,
    pub branch: Option<String>,   // without `refs/heads/`
    pub head: String,
    pub main: bool,
    pub current: bool,
    pub missing: bool,            // the folder has no `.git`
}
pub fn list(git: &Git) -> Result<Vec<Worktree>, GitError>;          // Git gives the main one first
#[derive(PartialEq)]
pub struct Losses { pub changed: Vec<String>, pub open: bool, pub commits: usize, pub ignored: Vec<String> }
impl Losses { pub fn refusal(&self) -> Option<String>; }            // the reason, with up to 10 names
pub fn losses(git: &Git, worktree: &Worktree) -> Result<Losses, GitError>;
pub fn remove(git: &Git, worktree: &Worktree, seen: &Losses) -> Result<(), GitError>;
pub fn add(git: &Git, from: &Branch, new: &str, parent: &Path, folder: &str) -> Result<PathBuf, GitError>;
pub fn free_name(name: &str, branches: &[Branch]) -> String;        // `main`, then `main-2`, `main-3`
pub fn folder_name(main: &Path, branch: &str) -> String;            // `shop` and `feature/a` give `shop-feature-a`
// branches.rs
pub struct Branch { /* as today */ pub worktree: Option<PathBuf> }  // only if another worktree uses this local branch
```

`losses` reads with `status --porcelain -z --untracked-files=normal --ignored=traditional` in the folder of the worktree. `open` is true for a merge, rebase, cherry-pick, revert, or bisect. `commits` comes from `rev-list --count HEAD --not --branches --tags --remotes`. `remove` calls `losses` again. If the result is not `seen`, it refuses. For a missing folder, both skip the files. `branches::list` adds `%00%(worktreepath)` to its format.

- [ ] Write the suite test `lists_worktrees`: the main folder, a worktree with a branch, and one with a commit. One more is in a folder with a space and Chinese letters, and one has a deleted folder. From a linked worktree, `main` and `current` are also correct.
- [ ] Write the suite test `adds_a_worktree`, with these cases. A free local branch without a new name. A used branch with a new name, which follows no remote branch. A remote branch with a new name, which follows it. `Feature/x` while `feature/y` exists gives the error of `check_folder`. These folders give an error, and no branch is left: one that is not empty, one in a worktree, `..`, and `a/b`.
- [ ] Write the suite test `names_what_a_delete_loses`. One worktree each has a changed file, a staged file, a new file, an ignored file, and an ignored folder. Others have an open merge, a bisect, and a commit without a branch. Check `Losses` and the refusal. The same is true with `status.showUntrackedFiles=no`.
- [ ] Write the suite test `a_delete_loses_nothing_else`. For each refused case, `remove` fails, and all files are the same. A file that appears after `losses` stops the delete. A worktree with only ignored files is gone after `remove`, and its branch stays. With a file that another program locks, the error says that a part of the folder is left, and has its path. A missing folder: only the entry of Git goes away.
- [ ] Write unit tests for `free_name` and `folder_name`. The second one covers `a:b`, `CON`, a dot at the end, and an empty branch name.
- [ ] Run them. Expected: they do not compile. Implement. Run the suite. Expected: all pass, with Git 2.34.1 and 2.56.1 too.
- [ ] Commit: `feat: create, list, and delete worktrees`.

### Task 3: Worktrees in the app

**Files:** create `src/app/worktrees.rs`, `ui/worktrees.slint`, `tests/window/cases/worktrees.ps1`. Modify `src/app.rs`, `src/app/ref_actions.rs`, `src/app/branch_menu.rs`, `ui/main.slint`, `ui/repository.slint` (export `Field`).

**Interfaces, consumes:** everything from Task 2. **Produces:**

```rust
impl App {
    pub async fn new_worktree(self: Rc<Self>, from: Branch);
    pub async fn manage_worktrees(self: Rc<Self>);
    pub async fn open_worktree(self: Rc<Self>, folder: PathBuf);                // starts this program with the folder
    pub async fn switch(self: Rc<Self>, branch: Branch);                        // both branch menus call it
}
```

`NewWorktreeWindow` works as `CloneWindow`: the folder name follows the branch name until the user changes it. `WorktreesWindow` works as `RemotesWindow`, with the actions `close`, `open`, and `remove`.

- [ ] Write `worktrees.ps1` with these steps.
  1. Right-click `feature/discount`, and select "New Worktree...". "New branch" is empty, and the folder is `bookshop-feature-discount`. "Create and Open" starts a second window with this title, and the first window does not change.
  2. Right-click `main`, and select "New Worktree...". "New branch" has `main-2`, and without a name the button is off. Close with Escape: no folder and no branch exists.
  3. Select `feature/discount` in the menu at the top: the question has the path. "Cancel" changes nothing. In the log, the menu of this branch has "Open Worktree" and no "Switch".
  4. Open "Worktrees...": two lines, with the marks "main" and "current". For the current one, "Open" and "Delete..." are off.
  5. Write a new file into the worktree, and select "Delete...": the message names the file, and everything stays. Replace it with an ignored file: the question names it. "Cancel" keeps it, and "Delete" removes the folder. The branch is still in the log.
  6. Create a worktree, rename its folder, and open the list: the line says "missing", and "Open" is off. The question says that the folder can be on another drive.
- [ ] Run it. Expected: "not found: New Worktree...".
- [ ] Implement. Create through `run_write`, so that the console shows the command, and a second action cannot start. A failed create opens the window again with the same values, as the clone does.
- [ ] Run `worktrees`, `refs`, `repositories`, `favorites`, `delete-branch`, `settings`, `recent`. Expected: all pass.
- [ ] Commit: `feat: manage worktrees in the app`.

### Task 4: Old lines in the editor

**Files:** modify `src/diff.rs`, `src/editor.rs`, `src/theme.rs`. Test: unit tests in `src/diff.rs`, `tests/suite/diff.rs`.

**Interfaces, produces:**

```rust
// diff.rs
/// Old lines for the one-column view.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct OldLines { pub above: usize, pub below: usize, pub text: String }   // new lines above the block; at its end
pub fn old_lines(hunks: &[Hunk], old: &str) -> Vec<OldLines>;
pub struct FileDiff { /* as today */ pub old_lines: Vec<OldLines> }            // also with "Ignore Spaces"
// editor.rs
impl Editor {
    /// Changes the columns of a diff. The text, the caret, and Undo stay. `None` gives two columns.
    pub fn set_one_column(&mut self, old: Option<Vec<OldLines>>);
}
// theme.rs: `Colors` gets `old_text`. The background is `deleted`.
```

In one column, the editor does this:

- The left pane has no width, and it does not take part in the scroll position, in `go_to`, and in `find_changes`.
- An annotation shows `text` at the line `above`. For `above == 0` in an editable pane, it is at the line `below`, or at line 1 for a deleted block. In a read-only pane, `show` adds the empty line at the top, as it does for gaps today, so the old lines are above.
- The gaps of the right side do not exist. `realign` also places the old lines again.
- The screen lines of a block are its old and its new lines. `symbols` uses only the right pane. "Next Change" goes to the first old line, or to the first new line of an added block.

- [ ] Try first, in a throwaway copy: tabs, a line with 20,000 characters, Chinese text, and a deleted block of 20,000 lines. Write into the ledger what Scintilla shows. If it shows a tab as a symbol, `old_lines` replaces it with spaces up to the next multiple of the tab width.
- [ ] Write the unit test `old_lines_of_blocks`: an added, a changed, and a deleted block, and a block at line 1. The old text has `\r\n`, and no last line end. Check `above`, `below`, and `text`.
- [ ] Write a suite test for 60 random pairs of files. Remove the added and changed lines from the new text, and insert the `old_lines` at `above`: the result is the old text. Do this also with "Ignore Spaces", for the blocks that Git shows.
- [ ] Add `old_text` to the contrast tests in `theme.rs`. Expected: at least 4.5 on `deleted`, in both themes.
- [ ] Run them. Expected: they do not compile. Implement the part in `diff.rs`, and then the editor. Task 5 tests the editor in the app.
- [ ] Commit: `feat: find the old lines for a diff in one column`.

### Task 5: The one-column view in the app

**Files:** modify `src/state.rs`, `src/app.rs`, `src/app/view.rs`, `src/app/edit_view.rs`, `src/app/commit_tab.rs`, `ui/main.slint`. Create `tests/window/cases/one-column.ps1`. Test: `tests/suite/state.rs`.

**Interfaces, consumes:** `FileDiff::old_lines`, `Editor::set_one_column`. **Produces:** `State::one_column: bool`. In `Main`: `in-out property <bool> one-column`, `in property <bool> needs-two-columns`, and `callback columns-changed()`.

The button "One Column" is beside "Ignore Spaces", and only for a diff. `columns-changed` waits for `settle_blocks`. If the save fails, the view and the button stay as they were. It then calls `set_one_column`, and does not load the text again. The view has two columns while `choice_of(path)` has a block that is split. The button is then off. Its description is "A block is split into lines, so this file needs two columns."

- [ ] Write the suite test in `state.rs`: `one_column` is the same after `format` and `parse`. An old file gives false.
- [ ] Write `one-column.ps1`. Its helper reads the annotations with `SCI_ANNOTATIONGETTEXT`, and single pixels from the picture. The file has a changed block, an added block, a deleted block between them, and a change in line 1.
  1. Two columns: the picture is the same as the one of 0.8.0. Press "One Column": the old lines are at the correct lines, the left pane has no width, and the caret is at the same line.
  2. Type a line directly above an old line, and one directly below it. Wait for the save: the file has exactly these two new lines, and its `\r\n`. The old lines moved. Ctrl+Z takes back both. Type in line 1, and delete all of line 1.
  3. Press the button during an edit that is not saved: the text and Undo stay. Lock the file with another program, and press the button: the message about the save appears, and the view stays.
  4. Click the checkbox and the arrow of the deleted block: only this block changes. Ctrl+Space and F7 go through all four blocks in their order.
  5. "Move to Another Changelist..." and "Show History for Selection" work. "Split Chunks..." changes the view to two columns, and the button is off. "Join Lines" gives one column again.
  6. A diff of a commit, of a stash, and of two branches has the old lines of line 1 above it. "Ignore Spaces" works. A conflict has three columns, and no button. "File" has no old lines.
  7. Restart: still one column. Change the theme: the old lines have the new colors. "Find" finds no text of an old line.
- [ ] Run it. Expected: "not found: One Column".
- [ ] Implement. The hash in `show_panes` includes the columns and the old lines.
- [ ] Measure a file with 20,000 changed lines: time from the click to the picture, in both views. Expected: one column is not slower. If it is, set the annotations while the redraw is off.
- [ ] Run `one-column`, `edit`, `edit-outside`, `lines`, `parts`, `revert-block`, `list-blocks`, `words`, `merge`, `line-history`, `theme`, `stash`. Expected: all pass.
- [ ] Commit: `feat: show a diff in one column`.

### Task 6: Documents and final checks

**Files:** modify `README.md`, `CHANGELOG.md`, `PRIVACY.md`, `docs/guide.md`, `docs/roadmap.md`, `docs/manual-checklist.md`. Create `docs/images/one-column.png`.

- [ ] Guide: a section for worktrees, and a part about one column in the section for the diff, with the picture. Name the two limits of the one-column view, and that submodules in a new worktree are empty at the start. README: one line for each feature, and no new picture.
- [ ] PRIVACY.md: say that worktrees share the favorites, the protected branches, and the sign-off line in the file of the main folder.
- [ ] Roadmap: mark the two items. CHANGELOG: under "Not released yet".
- [ ] Manual checklist: a worktree on a removable drive, and one column on two monitors with different scales.
- [ ] Run the suite with Git 2.34.1, 2.53.0, and 2.56.1, and then all window tests. The screen must be unlocked for the tests with the clipboard.
- [ ] Measure the size of the program, and the memory with a small repository and with 60,000 commits.
- [ ] Commit: `docs: describe the features of 0.9.0`.
- [ ] Independent review of the complete branch in a separate clone, with the review focus above. Fix findings that are critical or important, each with a test that fails first. Then a ponytail review, and fix what makes sense.
