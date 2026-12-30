# Release 0.4.0, branches, commits, and stash: design

> Note: this work was planned as 0.4.0. It is a part of release 0.3.0.

Date: 2026-12-30. Status: approved on 2026-12-30.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) and the [design of 0.3.0](2026-12-30-find-things-design.md) still apply.

## Intent

The owner uses the app each day in place of IntelliJ. These tasks still need IntelliJ or a terminal:

- Clean up branches, and set a tag.
- Put open work aside for a moment.
- Take one commit from another branch, or take a commit back.

## Goals

- Create, rename, and delete branches. Create, push, and delete tags.
- Stash the open changes, look at a stash, apply it, and drop it.
- Cherry-pick a commit, revert a commit, and undo the last commit.
- Solve the conflicts of a stash, a cherry-pick, and a revert in the merge screen.

## Non-goals

- Delete a branch or a tag on the remote.
- Switch to a tag or to a commit without a branch.
- Tags with a message, and signed tags.
- Cherry-pick or revert several commits, or a merge commit.
- Stash single files, start a branch from a stash, and pop a stash (apply and drop in one step).
- Solve the conflicts of a rebase.

## Anti-goals

- No action loses work without a question before it.
- No action changes the remote, except Push and "Push Tag...".

## Approaches

| Approach | Trade-off | Result |
|---|---|---|
| A. Branches, tags, and stashes in the list of the log panel | Least code, but the user must open the log to reach a stash | Not chosen |
| B. A second menu for each entry of the branch menu | Works with a closed log, but needs more clicks, and a stash shows no files | Not chosen |
| C. Branches and tags in the log panel, and a "Stash" tab next to "Commit" and "Files" | One more screen, but it is the layout of IntelliJ | Chosen by the owner |

## Facts from the tests

Git 2.53 and Git 2.34.1 gave the same results, except where the text names a version.

- If there are staged changes, or an open change in the same file, a cherry-pick and a revert refuse to start. Open changes in other files stay as they are, also after an abort.
- During a cherry-pick, Git refuses a commit of selected files. A commit of the staged files works, and it keeps the original author.
- A cherry-pick without any effect ends with an error, and `CHERRY_PICK_HEAD` stays. A revert without any effect also ends with an error, but `REVERT_HEAD` does not stay.
- A stash that ends in conflicts leaves no operation that Git can abort. `git reset --merge` deleted a new staged file in the test.
- After a stash with conflicts, Git keeps the stash. Git 2.34.1 then does not restore the unversioned files of the stash, and shows no message about it.
- If an unversioned file of the stash already exists on disk, Git restores only a part of the stash and reports an error.
- If a change is staged, Git applies a stash to the same file and can stop with conflicts. "Yours" is then the open work of the user. For a change that is not staged, Git refuses.
- After a stash or a solved conflict, some files stay staged. A cherry-pick then refuses to start, also with files that are only marked as new (`git add --intent-to-add`).
- A deleted tag that is still on the remote comes back with the next fetch.
- `git stash drop` accepts a position, such as `stash@{1}`, but no hash.
- With the option `--literal-pathspecs`, Git 2.53 stashes unversioned files but also leaves them on disk. Git 2.34.1 does not do this. The app now sets literal paths through the environment, and turns them off for this command.
- Git runs the hook `prepare-commit-msg` for a cherry-pick and a revert without conflicts, but not `commit-msg` or `pre-commit`. If the hook or a signature fails, a cherry-pick stays open. A revert leaves only staged changes.
- On Windows, `Feature/y` and `feature/z` use the same folder. Git then shows the wrong name, and marks no branch as the current one. The app refuses a new name with other upper or lower case letters in the folder part.
- Git cannot stash a file that is only marked as new. The app stages such files first.
- If a user commits by hand during a cherry-pick of several commits, `CHERRY_PICK_HEAD` is gone but the operation is still open.
- With `rerere.autoUpdate`, Git can solve a known conflict itself. It then waits for the commit.
- After a branch gets a new name, a push fails, because the name of the upstream branch (the matching branch on the remote) is different.

## Menu of a commit

A right-click on a commit in the log selects it and opens this menu. The menu is the same in a file history.

| Entry | Off if |
|---|---|
| New Branch... | |
| New Tag... | |
| Cherry-Pick | The commit is a merge, or another operation is open |
| Revert Commit | The commit is a merge, or another operation is open |
| Undo Commit | The commit is not the last one, is a merge, has no parent, or another operation is open |

An open operation is a merge, a rebase, a cherry-pick, a revert, or a file with conflicts.

- Cherry-Pick and Revert Commit create the new commit immediately, without a question. The user can remove the commit with Undo Commit, and then revert the files. (call)
- If the action has no effect, the app cleans up and shows a message, such as "Nothing to cherry-pick. main already contains these changes."
- The app does not show staged changes, so it unstages them before a cherry-pick or a revert. The files on disk do not change. After the action, new files are marked as new again. If the action stops with conflicts, they are in the group "Unversioned". (call)
- If Git solves all conflicts of the action itself, the Commit tab opens, and the user commits. (call)
- If an open change is in a file of the commit, the app does not start the action. The message names the files. Git alone starts in some of these cases, and the open change then gets lost or goes into the new commit.
- If a hook stops the new commit, the app shows its text. The changes of the action stay open.
- If the staged version of a file differs from the file on disk, the app does not start the action. A message names the file. Without this rule, the staged version is lost.
- Undo Commit removes the last commit and keeps its changes as open changes. Files that the commit added stay in the group "Changes", so the next commit contains them again.
- If a remote branch already contains the commit, Undo Commit shows a message and does nothing.
- The message of the undone commit goes into the message box. If the box already has text, the old message goes below this text. (call)

## Branches

The branch list on the left of the log gets a right-click menu:

| Entry | Local branch | Remote branch |
|---|---|---|
| Switch | On, except for the current branch | On, as in the branch menu |
| New Branch... | On | On |
| Rename... | On | Not in the menu |
| Delete... | On, except for the current branch | Not in the menu |

- New Branch asks for the name, creates the branch at this commit or branch, and switches to it. The dialog names the start. The new branch has no upstream branch. (call)
- Rename asks for the name, with the old name as the start text. If the branch has an upstream branch, the app removes this link, but it keeps the remote. The next push then creates a branch with the new name on the same remote, and the old one stays there. The dialog tells this. (call)
- If the current branch or the upstream branch contains all commits of the branch, Delete works without a question. In all other cases, the app asks:

```
Delete feature/discount?
3 commits are not in main. If no other branch or tag has them, you lose them.
[Delete Anyway]  [Cancel]
```

- If the log shows only a deleted branch or tag, it goes back to "All". After a rename, it shows the renamed branch.

## Tags

- The branch list gets a group "Tags" at the end. The newest tag is first. A click shows the commits of the tag, like a click on a branch.
- New Tag asks for the name. It creates a tag without a message at the selected commit. (call)
- The first line of the menu of a branch or a tag is its name. (call)
- The menu of a tag has "New Branch...", "Push Tag...", and "Delete Tag...".
- Push Tag asks first, and it names the tag and the remote. A pushed tag is public, and it can start a release. (call)
- The remote is the one of the current branch. Without one, it is the only remote, or `origin`. The first push of a branch uses the same rule.
- Delete Tag asks first. The question tells that a tag on the remote stays there, and that the next fetch then brings it back. (call)

## Stash tab

```
Commit | Files | Stash          src/shop/Order.java
[Stash Changes...]              --------------------
v my work          12-30 15:20  diff of the
    src/shop/Order.java         selected file
    notes.txt
> try discounts    12-28 10:05
```

- The list has the newest stash first. A click on a stash opens its files below it. Only one stash is open at a time. (call)
- A click on a file shows its diff against the commit where the stash started. An unversioned file appears as a new file.
- Without stashes, the tab shows "No stashes."
- "Stash Changes..." is a button in this tab. It is also in the right-click menu of the Commit tab. It is off without open changes, without a commit, and during an open operation.
- The dialog has a text field for the message and a checkbox "Include unversioned files". The checkbox is on at each start of the dialog. The message can be empty. Git then uses its own text.
- The app stashes all open changes, not only the checked files. The dialog tells this. (call)
- The menu of a stash has "Apply" and "Drop...". The app asks before it drops a stash.
- Apply keeps the stash in the list, also without conflicts. (call)
- If an unversioned file of the stash already exists on disk, the app does not start Apply. The message names the files.
- If an open change is in a file of the stash, the app does not start Apply. The message names the files. This rule also applies to staged changes, so "Accept Theirs" cannot overwrite open work.
- If Git ignores such a file, Apply does not start either. Git alone replaces the file without a message.
- If Apply stops with conflicts, a message tells that the stash stays in the list.
- If Git did not restore the unversioned files because of conflicts, the app restores them.
- Stash positions can change in the background. Apply and Drop are off during an open operation. Before each of them, the app looks for the hash of the stash again, and uses its new position.

## Conflicts

The merge screen now also works during a cherry-pick, during a revert, and after a stash. The Commit tab shows which operation is open:

| Operation | Yours | Theirs | Abort |
|---|---|---|---|
| Merge (as now) | Current branch | Merged branch | Yes |
| Cherry-pick | Current branch | Selected commit | Yes |
| Revert | Current branch | State before the reverted commit | Yes |
| Stash | Current branch | Stash | No |

- During a cherry-pick or a revert, the checks are fixed. The commit contains the files of this operation, and all other open changes stay open.
- If the user edits a file of this operation again after it is solved, the commit contains the version on disk. The files of the operation are the staged files and all files that the selected commit changes.
- The message box gets the message that Git prepared, as for a merge.
- If all conflicts are solved and no change is left, the Commit button is off. The banner tells the user to abort.
- Abort asks first, as for a merge.
- After a stash, the solved files are normal open changes.
- Git does not record where conflicts without an operation come from. A stash is the usual reason, but a command in a terminal is also possible. The banner is therefore neutral: "Some files have conflicts. Select each file under Conflicts, and solve it."
- For such conflicts, "Accept Yours" and "Accept Theirs" for a complete file ask first, because the other version can be the only copy. (call)
- If a cherry-pick or a revert of several commits started in a terminal, the app does not touch it. The banner is the same as now: "Finish it in a terminal."

## Structure

| Part | Change |
|---|---|
| `branches` | A start for `create`, `rename`, `delete`, and the choice of the remote as its own function |
| `tags` (new) | List, create, push, and delete |
| `stash` (new) | List, files, push, apply, and drop |
| `pick` (new) | Cherry-pick, revert, abort, and undo |
| `status` | Marks the staged entries, and an operation with several commits |
| `commit` | The commit of a cherry-pick or a revert |
| `app/log_panel` | The menus of a commit, a branch, and a tag |
| `app/stash_tab` (new) | The state of the Stash tab |
| `app/commit_tab`, `app/view` | All places that ask for a merge now ask for an operation that the app can finish |
| `ui` | The tab, the tags in the branch list, and a checkbox in the dialog |

The app has no new dependency.

## Order of the work

1. Menu of a commit, branches, and tags.
2. Conflicts of a cherry-pick, a revert, and a stash.
3. Stash.
4. Cherry-pick, revert, and undo.

## Tests

- Tests with real repositories for each action, with and without conflicts, and with other open changes that must stay.
- Tests for each case that Git refuses: staged changes, a change in the same file, an existing unversioned file, and a name that exists.
- Tests for names with special characters, a tag with the name of a branch, and a rename that changes only upper or lower case.
- Tests that an abort and an undo restore the state before the action.
- Window tests on an invisible desktop for the menus, the dialogs, the Stash tab, and the merge screen of each operation.
- The suite runs with the current Git and with Git 2.34.1.

## Limits

- The program is at most 20 MB. With a normal repository open, private memory is at most 60 MB.
- A repository with 1,000 tags opens as fast as now.
