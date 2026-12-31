# Edit the history, reset, and compare: design

This is the first part of 0.5.0. The user selected the approach on 2026-12-31. The user approved this design on the same day.

## Goal

You can correct your own commits before other people get them. You can also move a branch back, and compare two commits or two branches. The model is IntelliJ.

## Select several commits

A click selects one commit, as now. Ctrl and a click adds or removes a commit. Shift and a click, or Shift and an arrow key, selects a range. A right-click on a selected commit keeps the selection.

If the log loads again, the selected commits stay selected. A file history also accepts several commits, but only for "Compare".

## Menu of the log

For one commit, the menu gets these entries:

- "Edit Commit Message..."
- "Drop Commit..."
- "Reset Current Branch to Here..."

For several commits, the menu has only these entries:

- "Squash Commits..."
- "Drop Commits..."
- "Compare", for exactly two commits

## Edit, squash, and drop

- "Edit Commit Message..." opens a dialog with a text box of several lines and the old message.
- "Squash Commits..." makes one commit from the selected ones. The dialog starts with all messages, and the oldest is first. The new commit has the author and the date of the oldest commit.
- "Drop Commits..." asks first, and shows the commits.

The app makes the new commit with `git commit-tree`. It then moves the later commits with `git rebase --merge --autostash --onto`. An edit or a squash keeps the files of the last commit, so it causes no conflict. A drop can cause a conflict. The Commit tab then shows the rebase, as in 0.4.0.

A change of the history starts only in these conditions. If not, the app tells you the reason:

- The commits are on the current branch.
- The commits are next to each other.
- No merge commit is among them or after them.
- No other operation is open.
- The remote branches `main` and `master` do not have the commits.
- At least one commit stays on the branch after a drop.
- The clone has the commit before the selected ones.
- No file that Git does not track is in the place of a file that the rebase needs. If Git ignores such a file, it overwrites it without a warning. This condition is also for a normal rebase.

If another remote branch has one of the changed commits, the app asks first, because you then need a force push.

The hook `commit-msg` does not run for a new message. If `commit.gpgsign` is on, the app also signs the new commit.

If "Amend" is on, the app turns it off before each of these actions, because the last commit changes.

## Reset

"Reset Current Branch to Here..." opens a dialog with three choices:

| Choice | Command | Your open changes | Changes of the removed commits |
| --- | --- | --- | --- |
| Keep all changes (default) | `git reset --mixed` | stay | become open changes |
| Discard the commits, keep open changes | `git reset --keep` | stay | are gone |
| Discard everything | `git reset --hard` | are gone | are gone |

IntelliJ also has "Soft". It is different only in the staging area, which this app does not show.

The dialog says how many commits leave the branch, and how many of them no other branch or tag has. If "Discard the commits, keep open changes" touches a file with an open change, Git refuses, and nothing changes. After "Keep all changes", a file that is new in the removed commits is a new file in "Changes". Files that Git does not track stay in all three cases. If the reset needs the place of such a file, the app stops, because `git reset --hard` overwrites the file without a warning.

A reset can also move the branch to a commit that is not in it, as in IntelliJ. The dialog then says so.

## Compare

- Two selected commits: select "Compare" in the menu. The older one in the log is on the left.
- Two branches: right-click a branch or a tag, and select "Compare with Current". The current branch is on the left.

The details pane shows the changed files between the two, and its text names both sides. A click on a file opens the normal diff. The diff compares the two states directly, and not only the changes since the branches split.

## Changes during a question

Each action compares the branch and the last commit with the ones from the question, as in 0.4.0. If they are different, it stops with an error.

## Approaches

| Approach | Decision |
| --- | --- |
| Make the new commit first, then rebase the later commits onto it | Selected. A test with Git 2.34.1, 2.53.0, and 2.56.1 kept the open changes, the dates, and the final files |
| Write a list of steps for `git rebase -i` | It can squash commits that are not next to each other. But it can cause conflicts, and the app must act as the editor of Git |

## Not included

- "Fixup" and "Squash Into"
- A new order of commits, and a window for an interactive rebase
- A squash or a drop of commits that are not next to each other
- A comparison with the open files
