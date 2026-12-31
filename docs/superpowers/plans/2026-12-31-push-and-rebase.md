# Push, Pull, and Rebase Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Preview and force a push, select merge or rebase for a pull, and do a complete rebase in the app.

**Architecture:** `src/push.rs` and `src/rebase.rs` hold the Git work, and the suite tests them with real repositories. `src/app/sync.rs` holds the push window and the questions. `status.rs` reads the state of a rebase, and `merge.rs` swaps the sides.

**Tech Stack:** Rust, Slint, the installed Git (2.34 or later)

**Spec:** `docs/superpowers/specs/2026-12-31-push-and-rebase-design.md`

## Global Constraints

- Git 2.34.1, 2.53.0, and 2.56.1 pass all tests.
- No new dependency. No editor of Git can open: `GIT_EDITOR=:`.
- A rebase uses `--merge --autostash`. A force push uses `--force-with-lease=<ref>:<hash>`.
- The protected names are `main` and `master`.
- Only a network command can stop with "Cancel".

## Review Focus

- A push target with another name, another remote, or no local copy: never push to a wrong branch.
- Open changes during a rebase, with new, renamed, and partly staged files: nothing gets lost.
- A rebase that stops for another reason than a conflict: the user sees the reason, and can abort.
- The repository changes while a window is open: no command runs on a state that the user did not see.
- "Yours" and "Theirs" in the panes, the buttons, and the menus: all use the same side.

### Task 1: The commits of a push

**Files:** create `src/push.rs`, `tests/suite/push.rs`. Modify `src/log.rs`, `src/branches.rs`, `tests/suite/branches.rs`.

**Interfaces:** produces
`Outgoing { branch, head, remote, target, known: Option<String>, new_upstream: bool, commits: Vec<Commit>, removed: Vec<Commit> }`,
`outgoing(&Git) -> Result<Outgoing, GitError>`, `push(&Git, &Outgoing, force: bool, &Cancel) -> Result<(), GitError>`,
`is_rejected(&GitError) -> bool`, `Outgoing::is_protected()`, `Outgoing::label()`, `Outgoing::tracking()`.

- [ ] Write tests for a new branch, a second push, and a branch behind the remote.
- [ ] Write tests for the targets: `pushRemote`, another name with each `push.default`, and a push rule.
- [ ] Write tests for an old lease, and for a head that changed. The old tests of `branches::push` keep their assertions.
- [ ] See them fail. Implement. See them pass. Commit.

### Task 2: The push window

**Files:** create `ui/push.slint`, `src/app/sync.rs`. Modify `ui/main.slint`, `src/app.rs`, `src/app/branch_menu.rs`, `src/app/commit_tab.rs`, `src/app/log_panel.rs`.

**Interfaces:** consumes task 1. Produces `App::push(self: Rc<Self>)`, and `App::modal` with a generic answer.

- [ ] Window test `push`: the window lists the commits, a file opens its diff, "Push" sends them, and "Force Push..." asks first.
- [ ] Implement, and commit.

### Task 3: The rebase and its sides

**Files:** create `src/rebase.rs`, `tests/suite/rebase.rs`. Modify `src/status.rs`, `src/merge.rs`, `src/pick.rs`.

**Interfaces:** produces
`rebase::Outcome { Done, Stopped, Stashed }`, `rebase::Check { commits, pushed, merges, up_to_date }`,
`check(&Git, onto)`, `start(&Git, onto)`, `resume(&Git)`, `skip(&Git)`, `abort(&Git)`, and
`status::Rebase { step, total, subject }` in `Status::rebase: Option<Rebase>`.

- [ ] Write tests for a clean rebase with open, new, and staged changes.
- [ ] Write tests for a conflict with continue, skip, and abort, and for a rebase from a terminal.
- [ ] Write tests for open changes that do not fit, a hook that stops a commit, and a submodule.
- [ ] Write tests for the swapped sides in `load`, `accept`, and `side_has_markers`.
- [ ] See them fail. Implement. See them pass. Commit.

### Task 4: The rebase in the window

**Files:** modify `ui/commit.slint`, `ui/dialog.slint`, `src/app/sync.rs`, `src/app/commit_tab.rs`, `src/app/branch_menu.rs`, `src/app/ref_actions.rs`.

- [ ] Unit tests for the banner. Window test `rebase`: start, solve, continue, skip, and abort.
- [ ] The pull and the refused push ask "Merge" or "Rebase". Window test `diverged`.
- [ ] Implement, and commit.

### Task 5: Documents and pictures

- [ ] README, roadmap, manual checklist, and new pictures. Commit.

### Finish

- [ ] The complete suite with all three Git versions, all window tests, and one fresh review of the branch.
