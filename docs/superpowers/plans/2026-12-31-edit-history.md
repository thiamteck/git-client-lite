# Edit the History, Reset, and Compare Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Edit, squash, and drop commits, reset the branch, and compare two commits or branches in the log.

**Architecture:** `src/history.rs` and `src/reset.rs` hold the Git work, and the suite tests them with real repositories. The later commits move with the code of `src/rebase.rs`. `src/app/history.rs` holds the questions. The log keeps the selected commits in `LogModel`.

**Tech Stack:** Rust, Slint, the installed Git (2.34 or later)

**Spec:** `docs/superpowers/specs/2026-12-31-edit-history-design.md`

## Global Constraints

- Git 2.34.1, 2.53.0, and 2.56.1 pass all tests.
- No new dependency. No editor of Git can open.
- The protected names are `main` and `master`, as for a force push.
- Each action compares the branch and the last commit with the ones from its question.

## Review Focus

- Open changes, new files, and files that Git does not track: no action loses them, except "Discard everything" for open changes.
- A selection that changes while the log loads again: no action runs on commits that the user did not select.
- Messages with several paragraphs, lines with `#`, and characters outside ASCII: they stay the same.
- The first commit, merge commits, and a branch without a remote: a clear reason, and no broken history.
- A drop that stops with a conflict: the user can continue or abort, as in a rebase.

### Task 1: Edit, squash, and drop

**Files:** create `src/history.rs`, `tests/suite/history.rs`. Modify `src/rebase.rs`, `src/push.rs`, `src/lib.rs`.

**Interfaces:** produces
`Selection { place, newest, base: Option<String>, oldest, message, subjects: Vec<String>, pushed: usize }`,
`check(&Git, &[String]) -> Result<Selection, GitError>`, `replace(&Git, &Selection, message: &str) -> Result<rebase::Outcome, GitError>`,
`drop(&Git, &Selection) -> Result<rebase::Outcome, GitError>`, `push::is_protected(name: &str) -> bool`.

- [ ] Write tests for an edit of the first, a middle, and the last commit. Compare the author, the date, the message, and the open changes.
- [ ] Write tests for a squash, a drop, and a drop with a conflict.
- [ ] Write a test for each refusal of the design, and for a branch that changed.
- [ ] See them fail. Implement. See them pass. Commit.

### Task 2: Reset and compare

**Files:** create `src/reset.rs`, `tests/suite/reset.rs`. Modify `src/log.rs`, `src/lib.rs`, `tests/suite/log.rs`.

**Interfaces:** produces `reset::Mode { Mixed, Keep, Hard }`, `reset::Check { place, hash, leaving: usize, lost: usize, inside: bool }`,
`reset::check(&Git, hash)`, `reset::run(&Git, &Check, Mode)`, and `log::compare(&Git, old: (&str, &str), new: (&str, &str)) -> Result<(String, Details), GitError>`.

- [ ] Write tests for each mode with open changes, new files, and files that Git does not track.
- [ ] `git reset --hard` overwrites a file that Git does not track. Write a test that the app refuses this.
- [ ] Write tests for the count of lost commits, and for a comparison of two branches.
- [ ] See them fail. Implement. See them pass. Commit.

### Task 3: Several commits in the log

**Files:** modify `ui/log.slint`, `ui/main.slint`, `src/app/log_panel.rs`.

**Interfaces:** produces `LogModel::selected(current) -> Vec<Commit>`, and the callback `select-commit(row, mode)` with the modes 0 (one), 1 (Ctrl), and 2 (Shift).

- [ ] Write unit tests for the three modes, and for a list that loads again.
- [ ] Implement, and commit.

### Task 4: Menus and dialogs

**Files:** create `src/app/history.rs`, `ui/history.slint`. Modify `src/app/ref_actions.rs`, `src/app.rs`, `ui/main.slint`.

**Interfaces:** consumes tasks 1 to 3.

- [ ] Write unit tests for the menu entries of one commit and of several commits.
- [ ] Window test `edit`: edit a message, squash two commits, drop one, reset, and compare.
- [ ] Implement, and commit.

### Task 5: Documents and pictures

**Files:** modify `README.md`, `CHANGELOG.md`, `docs/roadmap.md`, `docs/manual-checklist.md`. Add a picture of the squash dialog.

- [ ] Make the picture on an invisible desktop, and commit.
