# Release 0.9.0, worktrees and a one-column diff: design

Date: 2027-01-02. Status: the owner selected both features, and a one-column view with editing. The owner approved this document on 2027-01-02.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) and the later designs still apply.

## Intent

The app is for daily use, and it works as IntelliJ does. Two larger gaps to IntelliJ are left before the coding agent. How do I work on two branches at the same time, without a stash? How do I read a diff in a narrow window?

A worktree is a second folder of the same repository, with another branch in it.

## Goals

- Create, open, and delete a worktree in the app.
- If another worktree uses a branch, offer that worktree, and do not show only the error of Git.
- Show a diff in one column, and edit the file there.

## Not in this release

- Setup scripts, `.worktreeinclude`, and the lock of a worktree. IntelliJ has them.
- "Checkout Anyway", which puts one branch into two worktrees. A commit in one of them makes the other one look changed.
- A forced delete of a worktree with changes (call).
- A search for a window that already shows the worktree. The app opens a new window (call).
- One column for the merge screen.
- Colors for words and syntax in the deleted lines of the one-column view (call).

## What must not happen

- A delete of a worktree removes a file or a commit, and the app did not say so before.
- A new worktree does not protect the branches that the user protected.
- A deleted line gets into the file after an edit in one column.
- The user cannot see which lines a commit takes.
- A save, a checkbox, or an arrow works on another block than the one on the screen.

## Approaches

| Feature | Chosen | Not chosen |
|---|---|---|
| List of worktrees | A small window, as for the remotes | A tab beside the log, as in IntelliJ. Most repositories have one worktree, so the tab is empty. |
| Delete | The app looks for losses first, and then renames the folder. Git removes its entry, and the app deletes the renamed folder. | Only `git worktree remove`. It deletes ignored files and commits without a branch, and asks nothing. With `status.showUntrackedFiles=no`, it also deletes new files. Before Git 2.56, it also deletes the files behind a link to another folder. |
| One column | The right side of today's diff, with the old lines between its lines | One text with the old and the new lines. The user can select old lines there, but each line number, block, and Undo needs a translation. |

## Worktrees

### Create

The right-click menu of a branch in the log gets the entry "New Worktree...", for local and remote branches. It opens this window:

```
┌ New Worktree ────────────────────────────────────────┐
│ From branch    main                                  │
│ New branch     [ main-2                           ]  │
│ Parent folder  [ C:\work              ] [ Browse... ]│
│ New folder     [ shop-main-2                      ]  │
│                                                      │
│                       [ Create and Open ] [ Cancel ] │
└──────────────────────────────────────────────────────┘
```

- If the branch is a local one and no worktree uses it, "New branch" can be empty. The worktree then uses the branch itself.
- If a worktree uses the branch, a new name is necessary. The field starts with the next free name, such as `main-2` (call).
- For a remote branch, the field starts with its name. The new branch follows the remote branch, as after "Switch". If a local branch with this name exists, the next free name is there.
- "New folder" starts with the name of the main folder and the branch. Each character that Windows does not accept becomes `-`. It follows the branch name until the user changes it.
- "Parent folder" starts with the folder that has the main folder in it.
- The app refuses a folder that exists and is not empty, and a folder in a worktree of this repository.
- The worktree opens in a new window of the app. The current window does not change.
- The check for upper and lower case in branch folders, which "New Branch..." has, also applies here.

### List

The repository menu gets the entry "Worktrees...". The window shows one line for each worktree: its folder, its branch or the short hash, and a mark for the main and the current one. If the folder is gone, the line says "missing".

- "Open" and a double-click open a new window. They are off for the current worktree, and for a missing folder.
- "Delete..." is off for the main and for the current worktree. Git does not allow the first one.
- For a missing folder, "Delete..." removes only the entry in Git. The folder can be on a drive that is not connected, so the question says this.

### A branch that is not free

If the user selects a branch of another worktree in the branch menu at the top, the app asks: "feature is open in C:\work\shop-feature." The buttons are "Open Worktree" and "Cancel". For such a branch, the right-click menu in the log shows "Open Worktree" in place of "Switch" (call).

### Delete

The app reads the worktree before the question, and again before the delete.

| The worktree has | The app |
|---|---|
| Changed or new files, or an open merge or rebase | Refuses, and names up to 10 files |
| Commits that no branch, tag, or remote branch has | Refuses. The user creates a branch first. |
| Ignored files, such as `.env` or a build folder | Asks, names up to 10 of them, and says that they are lost |
| Nothing of these | Asks with the path of the folder |

- The branch stays.
- If another program uses a file in the folder, Windows does not rename the folder. The app then says so, and nothing is deleted.
- A worktree with a submodule stays, because the commits of the submodule can be only there. Git alone also refuses this. The same is true for a repository inside the worktree that the index knows.
- The app refuses if the folder now has another repository or another worktree, or if another worktree is inside it. Git makes the first check itself, but the rename hides the folder from Git.
- The app refuses if `<folder>.deleted` exists. If a missing folder comes back during the question, it stays.
- The app never uses `--force`.

### What worktrees share

The app stores its file `git-client-lite.txt` in the Git folder of each worktree today. A new worktree therefore starts without the stars and the protected branches.

- From 0.9.0, all worktrees share the stars, the protected branches, and the sign-off line. They are in the file of the main folder.
- Each worktree keeps its own changelists, because its changes are its own.
- A worktree from an older version can have own values. If the main file has no value, the app uses the one of the worktree (call).
- If the app cannot read the shared file, a force push stops with an error, as today.

## One-column view

A test in a throwaway copy of the app shows that this works with Scintilla: colors, checkboxes, arrows, and line numbers stay correct.

```
 15        BigDecimal sum = items.stream()...
           return sum.add(shipping);                 gray, the old line
 16 ☑ »    return sum.add(shipping).max(minimum);    the new line
 17    }
```

- The bar above the diff gets the button "One Column". The app remembers the choice for all repositories. The default is two columns.
- The button also works for the diff of a commit, a stash, and a comparison.
- The old lines are gray, and they have no line number. They are not a part of the text, so an edit, a search, and a copy do not touch them.
- Everything from the right side of today works: edit, Undo, save, checkboxes, and arrows. The right-click menu works too.
- After an edit, the old lines move to their new place, as the gaps do today.
- A change of the button keeps the text, the cursor, Undo, and an edit that is not saved.

Two limits come from Scintilla and from the choice to keep editing:

- Scintilla shows such a text only below a line. If a change in an editable file starts at line 1, its old lines are below its new lines, and not above them. They are still gray (call).
- An old line has no checkbox of its own. If the user split a block of the file into single lines, the app shows this file in two columns. The button is then off, and a note in the bar gives the reason. The same is true for a block with more than 32,767 old lines, which is a limit of Scintilla. "Split Chunks and Include Selected Lines into Commit" does the same (call).

## Errors

All Git commands go through the same way as today: one at a time, with the error text of Git, and in the console.

## Tests

- The suite creates real worktrees with Git 2.34.1, 2.53.0, and 2.56.1. It tests each line of the table for the delete, and compares the files before and after.
- It tests the shared values from both worktrees, with an old file, and with a damaged file.
- A unit test compares the place and the text of the old lines with the diff, for random files and edits.
- Window tests: create, open, and delete a worktree. Edit, check, and revert in one column. Change the button during an edit.
- To measure: a file with 20,000 changed lines must not open much more slowly in one column than in two. The result for 20,000 separate changes is 1.2 seconds in one column, and 0.9 seconds in two. The app must stay below 15 MB on the disk, and close to 15 MB of memory.
- To try first: tabs, very long lines, and Chinese text in the old lines.
