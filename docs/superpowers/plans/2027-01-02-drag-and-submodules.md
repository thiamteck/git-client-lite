# Drag and drop, and conflicts in submodules: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user drags files and folders between changelists, and solves the conflict of a submodule in the app.

**Architecture:** `merge.rs` gets the checks and the switch for a submodule, and its public functions stay the same. `CommitTab` in Rust remembers the dragged files and finds the target list. `ui/commit.slint` only reports the mouse, and draws the highlight and the label.

**Tech stack:** Rust 1.100.1, Slint 1.19.1, the installed Git.

**Spec:** `docs/superpowers/specs/2027-01-02-drag-and-submodules-design.md`

## Global constraints

- Git 2.34 or newer. No new dependency. The program stays below 15 MB.
- The app never uses `--force` in a submodule, and never uses the network for "Accept".
- All texts follow the simple-english rules.
- Build and test: `mise exec -- cargo test -j 4`. Each task ends with `cargo clippy --all-targets --locked -- -D warnings` and `cargo fmt --check`.
- New tests compare paths by their real location, because the temporary folder on GitHub has a short name.
- Window tests run only through `tests/window/run.ps1`, at most three at a time, and not beside the suite.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed.

## Review focus

1. A submodule with a commit that no branch has, such as the result of a merge that the user made there. "Accept" refuses. Task 1.
2. A conflict in a submodule during a rebase. "Accept Yours" takes the commit of the user, and not stage 2. Task 1.
3. A submodule with a hook `post-checkout` that fails. Git switched already, so the conflict must be solved. Task 1.
4. A refresh during a drag that removes a row above the target. The dragged file moves, and no other one. Task 2.
5. A file with blocks in two lists, dragged onto the list with its other blocks. It becomes one row, and the checks follow the target. Task 2.

---

### Task 1: Accept a side of a submodule

**Files:** modify `src/merge.rs`, `src/app/merge_view.rs`. Test: `tests/suite/merge.rs`, `tests/suite/common.rs`.

**Interfaces, produces:**

```rust
/// Tells if the conflict is about the commit of a submodule.
pub fn is_submodule(git: &Git, path: &str) -> bool;
```

`load` and `accept` keep their signatures. For a submodule, `load` returns `Loaded::Notice` with the text of the spec.

- [ ] **Step 1: Add a test repository.** `TestRepo::submodule_conflict()` in `common.rs` makes a submodule `sub` with the branches `x` and `y`, and a merge of `side` (commit `y`) into `main` (commit `x`) that stops. It uses `protocol.file.allow=always` only in its own commands.
- [ ] **Step 2: Write the failing tests** in `tests/suite/merge.rs`:
  - `accepts_a_side_of_a_submodule`: for both sides, the index has one entry with stage 0 and the commit of the side, `HEAD` of `sub` is the same commit, and `git status --porcelain` has no second letter for `sub`.
  - `accepts_your_side_of_a_submodule_in_a_rebase`: `Take::Yours` gives the commit of the user's branch.
  - `accepts_a_side_of_an_empty_submodule`: after `submodule deinit`, the index has the commit, and the folder stays empty.
  - `accepts_the_commit_that_a_submodule_has`: `sub` is at your commit and has a changed file. `Take::Yours` works, and the change stays.
  - `a_submodule_keeps_its_work`: for `Take::Theirs`, with a changed file, a new file, an open merge, and a commit without a branch, `accept` returns an error, the three stages stay, and `HEAD` of `sub` does not move. With an ignored file, `accept` works, and the file stays.
  - `a_submodule_without_the_commit`: the commit of their side is not in `sub`. `accept` returns an error with the word "fetch", and `load` has the text "(not on this computer)".
  - `a_failed_hook_in_a_submodule`: `post-checkout` ends with 1. `accept` works.
  - `shows_the_commits_of_a_submodule`: `load` has both short hashes and both subjects.
  - Change `does_not_accept_a_side_of_a_submodule` to the case that stays: one side deleted the submodule. The error text is "One side deleted this submodule, or has a file in its place. Solve the conflict in a terminal."
- [ ] **Step 3: Run them.** `mise exec -- cargo test --test suite merge::`. Expected: the new tests fail with "Solve the conflict in a terminal."
- [ ] **Step 4: Implement** the steps 1 to 7 of the spec as `accept_submodule(git, path, entries, stage) -> Result<(), GitError>` in `merge.rs`. Open the submodule with `Git::open`, and make sure that its root is the folder itself, because Git finds the outer repository from an empty folder. Use `operation` from `status.rs` for step 3, and `git rev-list --count HEAD --not <sides> --branches --tags --remotes` for step 4. After the checkout, compare `HEAD` with the commit, and use this and not the exit code.
- [ ] **Step 5: Skip the two file questions.** In `App::accept`, `is_submodule` skips `can_replace_file` and `side_has_markers`.
- [ ] **Step 6: Run the tests** with Git 2.34.1, 2.53.0, and 2.56.1. Expected: all pass.
- [ ] **Step 7: Commit** `feat: accept a side of a submodule`.

### Task 2: The rules of a drag

**Files:** modify `src/app/commit_tab.rs`, `src/app/lists.rs`. Test: the unit tests in `src/app/commit_tab.rs`.

**Interfaces, produces:**

```rust
impl CommitTab {
    /// Remembers what the user drags. Returns false if this row cannot move.
    pub fn start_drag(&mut self, row: usize) -> bool;
    /// Returns the first and the last row of the list at this row, if the dragged files can go there.
    pub fn drop_range(&self, row: usize) -> Option<(usize, usize)>;
    /// Ends the drag. Returns the files that can still move, and the target list.
    pub fn end_drag(&mut self, row: usize) -> Option<(Vec<(String, String)>, String)>;
    pub fn cancel_drag(&mut self);
}
```

- [ ] **Step 1: Write the failing tests:**
  - `drags_a_file_and_a_folder`: a folder gives all its files of this list, and no file of another list.
  - `some_rows_do_not_move`: a heading, a conflict, an unversioned file, and each row during an open merge.
  - `a_drop_needs_another_list`: the own list, "Conflicts", "Unversioned Files", and a row after the end give `None`. An empty list and a closed list are a target.
  - `the_range_has_all_rows_of_a_list`: the first row is the heading, and the last one is the row before the next heading.
  - `a_refresh_during_a_drag`: a file is gone, and another one moved to a different list. `end_drag` returns only the rest. If nothing is left, it returns `None`.
  - `a_drag_moves_only_the_blocks_of_its_row`: with `tab_with_split`, a drop on the other list makes the file complete in that list.
- [ ] **Step 2: Run them.** `mise exec -- cargo test --lib commit_tab`. Expected: a compile error for the missing functions.
- [ ] **Step 3: Implement.** The dragged files are a field `dragged: Vec<(String, String)>`. Reuse `files_in`, `can_move`, and `list_of_row`. A change of the repository clears the field.
- [ ] **Step 4: Run the tests.** Expected: all pass.
- [ ] **Step 5: Commit** `feat: find the target of a drag between changelists`.

### Task 3: The drag in the window

**Files:** modify `ui/commit.slint`, `ui/main.slint`, `src/app/commit_tab.rs`, `tests/window/lib.ps1`. Create: `tests/window/cases/drag.ps1`, `tests/window/cases/submodule.ps1`.

**Interfaces, consumes:** the four functions of task 2, and `App::move_changes(&Moved, &str)`. **Produces** in `CommitTab` of Slint:

```
export struct DropRange { first: int, last: int }
callback start-drag(int) -> bool;
callback drop-range(int) -> DropRange;   // -1 and -1 without a target
callback end-drag(int);
callback cancel-drag();
```

- [ ] **Step 1: Write the window test `drag.ps1`.** `Send-Drag $from $to [-Steps]` in `lib.ps1` posts the button press, several moves, and the release. The test has these checks: a file moves to another list, a folder moves, a move of 3 pixels only selects the row, Esc cancels, a drop on "Unversioned Files" does nothing, a drop on a closed list works, and a click on a checkbox still works after a drag. It takes a screenshot during a drag.
- [ ] **Step 2: Write the window test `submodule.ps1`.** A merge stops at a submodule. The view has both commits. "Accept Theirs" solves the conflict, and "Commit" then completes the merge. The commit has the correct commit of the submodule.
- [ ] **Step 3: Run both** with the release build. Expected: `drag` fails at its first move, and `submodule` passes because of task 1.
- [ ] **Step 4: Implement the drag** with `moved` and `pointer-event` of the `TouchArea` of the row. The target row is the position in the list divided by `Theme.row`. A `Timer` scrolls while the mouse is within one row of an edge.
- [ ] **Step 5: Run** `drag`, `submodule`, `changelists`, `parts`, and `merge`. Expected: all pass. Look at the screenshot in both themes.
- [ ] **Step 6: Commit** `feat: drag changes to another changelist`.

### Task 4: Documents and the complete check

**Files:** modify `docs/guide.md`, `docs/roadmap.md`, `docs/manual-checklist.md`, `CHANGELOG.md`.

- [ ] **Step 1: Write the texts.** The guide gets the drag under the changelists, and the submodule under "Merge a branch". The changelog gets "Not released yet". The roadmap gets 0.10.0 with both features, and "Not planned" gets "Single lines of one block in different changelists. IntelliJ does not have this either." The checklist gets a drag with a real mouse, at 100% and 150% scale.
- [ ] **Step 2: Run everything:** the unit tests, the suite with the three Git versions and with a short `TEMP`, and all window tests. Measure the size, the memory, and the frame time of a drag with 1,000 files.
- [ ] **Step 3: Commit** `docs: describe the features of 0.10.0`.
- [ ] **Step 4: Review.** One independent reviewer in a separate clone, and then the ponytail review. Fix what makes sense, each fix with a failing test first.
