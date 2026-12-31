# Clone, Create, and Manage Remotes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Clone and create repositories, and manage remotes, in the app.

**Architecture:** `src/repository.rs` and `src/remotes.rs` hold the Git work, and the suite tests them with real repositories. `src/app/repositories.rs` holds the dialogs. A clone runs without an open repository, so `App::run_write` gets a part that takes a `Git`.

**Tech Stack:** Rust, Slint, the installed Git (2.34 or later)

**Spec:** `docs/superpowers/specs/2026-12-31-repositories-design.md`

## Global Constraints

- Git 2.34.1, 2.53.0, and 2.56.1 pass all tests.
- No new dependency. The app deletes only a folder that it created for the same clone.

## Review Focus

- A cancel or an error of a clone: no folder with files of the user disappears.
- A link or a junction as the new folder: the app does not follow it.
- A clone that is finished but not complete: the app opens it and shows the reason.
- A password in a URL: no dialog shows it, except the one that edits the URL.
- Another repository opens, or another command runs, while a dialog is open.

### Task 1: Clone and create

**Files:** create `src/repository.rs`, `tests/suite/repository.rs`. Modify `src/git.rs`, `src/lib.rs`.

**Interfaces:** produces `Git::outside(folder)`, `folder_name(url) -> String`,
`clone(url, parent: &Path, name, &Cancel) -> Result<(PathBuf, Option<GitError>), GitError>`,
`Place { Free, Repository, Inside(PathBuf) }`, `check(&Path) -> Result<Place, OpenError>`, `create(&Path) -> Result<(), GitError>`.

- [ ] Test: names from URLs, a clone into a new and an empty folder, refusals, a failed clone, a cancel, and a missing submodule.
- [ ] Test: each place, and that `create` keeps the files.
- [ ] See them fail. Implement. See them pass.

### Task 2: Remotes

**Files:** create `src/remotes.rs`, `tests/suite/remotes.rs`. Modify `src/lib.rs`.

**Interfaces:** produces `Remote { name, url, push_url: Option<String> }`, `list(&Git)`, `add(&Git, name, url)`,
`change(&Git, &Remote, name, url)`, `remove(&Git, name)`, `fetch(&Git, name, &Cancel)`, `hide_password(&str) -> String`.

- [ ] Test: list, add, rename with a connected branch, a new URL, remove, a fetch, bad names, and passwords.
- [ ] See them fail. Implement. See them pass.

### Task 3: Window

**Files:** create `ui/repository.slint`, `src/app/repositories.rs`. Modify `ui/main.slint`, `src/app.rs`.

- [ ] Add the three dialogs, the menu entries, and the buttons of the start screen.
- [ ] Write the window test `repos`, and look at pictures of each dialog.
- [ ] Update the README, the changelog, the roadmap, and the manual checklist. Commit.
