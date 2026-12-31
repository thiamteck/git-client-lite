# Push, pull, and rebase: design

This is a part of 0.4.0. The user approved this design on 2026-12-31.

## Goal

You see what a push sends before it goes out. You can rebase a branch, and you can solve its conflicts without a terminal. The model is IntelliJ.

## Push window

"Push" and "Commit and Push" open the window "Push Commits". It shows:

- the local branch and the target, for example `feature → origin/feature`
- the commits that the push sends
- the changed files of the selected commit

A click on a file shows its diff in the main window. The push window opens at the lower edge of the main window, so the diff stays visible.

The push sends exactly the commits in the window. If the branch changed in the meantime, the app stops with an error. The target follows the Git configuration: `pushRemote`, `pushDefault`, `push.default`, and the push rules of the remote. If the app cannot name the target, it shows an error.

## Force push

If the remote branch has commits that your branch does not have, "Force Push..." is on. The app then lists these commits, and asks first.

The command is `git push --force-with-lease=<branch>:<commit>`, with the remote commit that the window showed. If the remote branch has another commit, Git refuses.

The button is off for `main` and `master`. You cannot change this list.

## Pull

If both sides have new commits, the app asks "Merge" or "Rebase". It does not remember the answer.

If the remote refuses a normal push because it has new commits, the app gets them and asks the same question. After the update, it pushes again.

## Rebase

You start a rebase from the branch menu ("Rebase Current onto..."), or from the right-click menu of a branch ("Rebase Current onto This Branch"). The app uses `git rebase --merge --autostash`.

- If the current branch already has all commits of the other branch, the app says so.
- If a commit is already on a remote, or if the rebase removes merge commits, the app asks first.
- Git cannot stash a new file that it knows only by name. The app adds the content of such a file first.
- If a file is partly staged, the app does not start, because the stash loses the staged version.
- If a file left Git but is still on the disk, the app does not start, because Git cannot stash it.
- If Git cannot stash all changes, such as for a locked file, the app ends the rebase. The changes are then in the Stash tab.
- If your open changes do not fit after the rebase, Git still reports success. The app compares the stash list, and tells you.

If the rebase stops, the Commit tab shows the step, the total, and the commit. It has the buttons "Continue", "Skip Commit", and "Abort Rebase...". "Skip Commit" asks first. "Continue" is off while a file has a conflict. The message of the commit stays the same, also its lines that start with `#`. If the rebase stopped at a step without an open commit, such as `edit`, "Skip Commit" is off.

"Continue" adds the current content of all changed files, but not of submodules. The Commit button is off during a rebase.

A rebase from a terminal has the same buttons. The old "apply" type of a rebase still needs a terminal.

## Yours and Theirs

During a rebase, Git calls the other branch "ours". The app swaps the sides: "Yours" is always the commit that you made. This was a decision for this app, because no page of IntelliJ describes its names here.

## Changes during a question

The user can work in a terminal while a question is open. Before each command, the app compares the branch and the commit with the ones from the question. If they are different, it stops with an error.

## Approaches

| Approach | Decision |
| --- | --- |
| A window for the push, as in IntelliJ | Selected |
| A filter in the log for commits that you did not push | Less work, but not the way of IntelliJ |
| `git pull --rebase` | Not used. A stop during it can break the files on disk |

## Not included

Edit, squash, or reorder commits. "Checkout and Rebase". Tags in the push window. Favorite branches. A list of protected branches that you can change.
