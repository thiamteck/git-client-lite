# Daily Helpers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A message history, a diff without changes of spaces, and menu entries that ignore a file or a folder.

**Architecture:** The Git work is in `src/commit.rs`, `src/diff.rs`, and the new `src/ignore.rs`. The suite tests it with real repositories. The Commit tab and the diff bar only call it.

**Tech Stack:** Rust, Slint, the installed Git (2.34 or later)

**Spec:** `docs/superpowers/specs/2026-12-31-daily-helpers-design.md`

## Global Constraints

- Git 2.34.1, 2.53.0, and 2.56.1 pass all tests.
- No new dependency, and no new file of the app.

## Review Focus

- A selection of blocks before, during, and after "Ignore Spaces": the commit contains what the user checked.
- Hidden empty lines at the start, in the middle, and at the end of a file: both sides stay in line.
- A `.gitignore` without a line end at its end, with Windows line ends, or in another encoding: no line of the user changes.
- A linked worktree: the exclude file is in the main repository.
- A repository without commits, and a message history during a running command.

### Task 1: Message history

**Files:** `src/commit.rs`, `tests/suite/commit.rs`. **Produces:** `recent_messages(&Git) -> Vec<String>`.

- [ ] Test: messages of other branches, an amend, a merge, equal messages, several lines, and an empty repository.
- [ ] See it fail. Implement. See it pass.

### Task 2: Ignore spaces

**Files:** `src/diff.rs`, `src/state.rs`, `tests/suite/diff.rs`, `tests/suite/state.rs`.
**Produces:** one more parameter `ignore_spaces: bool` for `worktree_diff` and `commit_diff`, and `State::ignore_spaces`.

- [ ] Test: only real changes have a mark, no blocks, and equal heights after hidden empty lines.
- [ ] See it fail. Implement. See it pass.
- [ ] The view compares a hash to find a change. Add the marks to this hash, because the text stays the same.

### Task 3: Ignore files

**Files:** create `src/ignore.rs`, `tests/suite/ignore.rs`.
**Produces:** `File { Shared, Local }`, `add(&Git, path: &str, File) -> Result<bool, GitError>`. The result is true after Git ignores the path.

- [ ] Test: special characters, a folder, line ends, an existing rule, a canceled rule, UTF-16, and a linked worktree.
- [ ] See it fail. Implement. See it pass.

### Task 4: Window

**Files:** `ui/commit.slint`, `ui/main.slint`, `src/app.rs`, `src/app/commit_tab.rs`, `src/app/view.rs`.

- [ ] Add the two buttons, and the menu entries for files and folders. Extend the unit test of the menu.
- [ ] Write the window test `helpers`, and look at pictures of each part.
- [ ] Update the README, the changelog, the roadmap, and the manual checklist. Commit.
