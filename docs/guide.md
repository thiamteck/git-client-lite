# User guide

The features that you use most often come first. For the installation, see the [README](../README.md).

- [Commit](#commit)
- [Commit a part of a file](#commit-a-part-of-a-file)
- [Edit in the diff](#edit-in-the-diff)
- [Push and pull](#push-and-pull)
- [Branches, commits, and stash](#branches-commits-and-stash)
- [Find things](#find-things)
- [Worktrees](#worktrees)
- [Merge a branch](#merge-a-branch)
- [Rebase a branch](#rebase-a-branch)
- [Changelists](#changelists)
- [Change the history](#change-the-history)
- [Patch files](#patch-files)
- [Ignore files](#ignore-files)
- [Author and sign-off](#author-and-sign-off)
- [Repositories and remotes](#repositories-and-remotes)
- [Settings](#settings)
- [See the Git commands](#see-the-git-commands)

## Commit

The Commit tab shows your changes. "Changes" has the files that Git knows. "Unversioned Files" has new files. There is no staging step.

![The Commit tab with checked files, a diff, and the log](images/commit.png)

1. To see the changes of a file, click it.
2. Select the checkbox of each file that you want in the commit. A new file that is checked becomes part of the repository.
3. Type a message.
4. Click "Commit", or "Commit and Push".

To change the last commit, select "Amend" before you commit. To see the files without folders, click "Tree".

To use an earlier commit message again, click "History" above the message box, and select the message.

To discard the changes of a file, right-click it and select "Revert...".

### Generate a commit message

Claude Code can write the message for you. You need the program Claude Code on your computer, and you must be signed in to it. The app shows the button only if it finds `claude` in `PATH`. After an install of Claude Code, start the app again.

1. Select the checkboxes of your changes.
2. Click the star icon after "History". The first time, the app asks if it can send the changes.
3. Read the message, and change it if necessary. Then commit.

The message is one line. It follows the style of your last 15 commits. If the name of the branch has a ticket number, the message can use it. The app never commits by itself.

You can continue to work during the run. To stop it, click the icon again. If you type a message in the meantime, your text stays. The button is off during a merge, a rebase, a cherry-pick, or a revert.

Claude Code sends the checked changes to its AI provider and uses your own plan. If "Amend" is on, it also sends the changes of the last commit. The [privacy policy](../PRIVACY.md) has the details. In the [settings](#settings), you can select how Claude Code gets the changes:

- "Git diff" is the default and the faster way. The app sends the changes with the question. Above 60 KB, it cuts long changes.
- "File list" is for large commits. The app sends the list of files, and Claude Code reads only the changes that it needs.

## Commit a part of a file

A block is a group of changed lines that are next to each other. In the diff of a changed file, each block has a checkbox and an arrow.

- To leave a block out of the commit, clear its checkbox. The file in the list then has a dash.
- To take all blocks again, click the dash.
- To discard one block, click its arrow. The app asks first, because you cannot undo this.
- To change the checkbox at the cursor with the keyboard, press Ctrl+Space.

If the file changes on the disk, the app keeps your choice for the blocks that are still there. In a file with a dash, new blocks are not checked. If you edit a checked block in the app, it stays checked. A stronger color shows the changed words in a line.

To commit only some lines of a block, select them, and right-click the selection. Then select "Split Chunks and Include Selected Lines into Commit". Each line of the block now has its own checkbox. "Join Lines" in the same menu makes one block again. If you change a line of the block, the split is gone.

During a merge, a rebase, a cherry-pick, or a revert, you can commit only complete files.

![A diff with one block that is not checked](images/blocks.png)

## Edit in the diff

The right side of the diff of a changed file is an editor. The app saves your edit after a short pause, and also before each action, such as a commit. There is no save command.

If another program changed the file in the meantime, the app asks which text to keep. If a save is not possible, the title shows "Not saved", and the text stays in the editor.

To hide changes of spaces and empty lines, click "Ignore Spaces" above the diff. While it is on, you cannot select blocks. A commit still has all changes that you checked before.

### One column

To see a diff in one column, click "One Column" above it. The old lines are gray, and the new ones are below them. You can edit, select blocks, and revert blocks as in two columns. The gray lines are not a part of the text, so you cannot select or copy them. The app remembers your choice.

![A diff in one column](images/one-column.png)

- If you can edit the file and its first line changed, the old lines are below the new ones there.
- If a block is split into lines, the app shows this file in two columns. A note above the diff tells you so.

## Push and pull

![The push window with two commits and the files of one of them](images/push.png)

### Push

"Push" shows the commits before they go out. Click a file to see its diff in the main window. Then click "Push" again.

If the remote branch has commits that your branch does not have, you can select "Force Push...". It replaces those commits, for example after a rebase. If another person pushed in the meantime, Git refuses. The protected branches do not allow a force push. At the start, these are `main` and `master`, and you can change them in the [settings](#settings).

### Pull

If both sides have new commits, "Pull" asks you to merge or to rebase. To keep your choice, select "Do not ask again". To change it later, right-click "Pull". If the remote refuses a push because of new commits, the app asks the same question.

## Branches, commits, and stash

- To act on a branch or a tag, right-click it in the list beside the log.
- To start a branch or a tag at a commit, right-click the commit in the log. This menu also has "Cherry-Pick", "Revert Commit", and "Undo Commit".
- To put all open changes away, open the Stash tab and click "Stash Changes...".
- To put a branch first in its group, click its star in the branch menu. `main` and `master` have a star from the start.
- To see the files of a stash, click the stash. To bring its changes back, right-click it and select "Apply".

![The Stash tab with an open stash, and the diff of one of its files](images/stash.png)

"Cherry-Pick" copies one commit to the current branch. "Revert Commit" makes a new commit that takes back an old one. "Undo Commit" removes the last commit and keeps its changes. If a remote branch already has the commit, the app refuses.

If one of these actions has conflicts, solve them in the Commit tab, as after a merge. A stash stays in the list until you drop it.

## Find things

- To find a commit, type in the fields above the log. The first field accepts a part of the message or a hash.
- To see all commits of a file, right-click the file and select "Show History". The list also has the commits before a rename.
- To see the commits that changed some lines, select the lines in the file or in a diff. Then right-click them and select "Show History for Selection". The title shows the commit that the line numbers belong to.
- To see who changed each line, right-click the file and select "Annotate". Click an annotation to see its commit.

![Order.java with annotations, and its history in the log](images/annotate.png)

## Worktrees

A worktree is a second folder of the same repository, with its own branch. You can work on two branches at the same time, and you do not need a second clone.

1. In the list beside the log, right-click a branch, and select "New Worktree...".
2. To start a new branch there, type its name. If the branch is free, you can leave the field empty, and the worktree uses the branch itself.
3. Select the parent folder, and click "Create and Open". The worktree opens in a new window.

If the repository has submodules, their folders are empty in a new worktree. To fill them, run `git submodule update --init` there.

Git allows a branch in only one worktree. If you switch to a branch that another worktree uses, the app offers to open that worktree.

To see all worktrees, click the name of the repository, and select "Worktrees...". There you can also delete one. The branch and its commits stay.

- If a worktree has changes that are not in a commit, the app does not delete it. The same is true for commits that no branch has, for a merge or a rebase that is not complete, and for submodules. It is also true if another repository or worktree is in the folder.
- If the worktree has files that Git ignores, the app shows their names first. You cannot get them back.
- If a folder is missing, the app removes only its entry. Perhaps the folder is on a drive that is not connected, so look at the path first.

All worktrees share the favorite branches, the protected branches, and the choice for the sign-off line. Each one has its own changelists.

## Merge a branch

1. Open the branch menu, and select "Merge into Current...". Then select the branch.
2. Select a file under "Conflicts". The pane in the middle is the result, and you can edit it.
3. For each conflict, click "Take Yours", "Take Both", or "Take Theirs".

   ![A conflict in three panes, with a button for each side](images/merge-conflict.png)

4. Click "Apply". This writes the file and marks it as resolved.

   ![The same file after a click on Take Yours](images/merge-solved.png)

5. After the last file, click "Commit".

"Accept Yours" and "Accept Theirs" take one version of the whole file. "Abort Merge..." stops the merge.

### Submodules

A submodule is another repository in a folder of your repository. In a conflict, the two branches use different commits of it. The app shows both commits. "Accept Yours" and "Accept Theirs" select one, and switch the folder of the submodule to it.

- If the submodule has changes, an open merge, or a commit that is in no branch, the app refuses. So you do not lose work there.
- If the commit is not on your computer, open the submodule and click "Fetch" first.
- To use the changes of both commits, merge them in the submodule. Then right-click it in the Commit tab of the outer repository, and select "Mark as Resolved".
- If one branch deleted the submodule, use a terminal.

## Rebase a branch

A rebase moves the commits of the current branch onto another branch.

1. Open the branch menu, and select "Rebase Current onto...". Then select the branch.
2. If a commit has conflicts, solve its files as in a merge.
3. Click "Continue". The app then goes to the next commit.

![A rebase that stopped at the first commit, with a conflict in three panes](images/rebase.png)

"Skip Commit..." leaves the current commit out of the branch. "Abort Rebase..." goes back to the state before the rebase.

"Yours" is always your own commit. Git uses the opposite names during a rebase.

The app puts your open changes away during the rebase, and restores them after it. If they do not fit, a copy stays in the Stash tab.

You can also finish a rebase that you started in a terminal. Only the old type `git rebase --apply` still needs the terminal.

## Changelists

A changelist is a named group of changes. It keeps two pieces of work apart, so that you can commit them separately. At the start, there is only the list "Changes".

![Two changelists, and a file with blocks in both of them](images/changelists.png)

- To create a list, right-click a file and select "Move to Another Changelist...". Then select "New Changelist...".
- To move a file or a folder, drag it to another list. Esc cancels the drag.
- To move a folder, use the same entry in its right-click menu.
- To move only some blocks of a file, select their lines in the diff. Then use the same entry in the right-click menu of the diff.
- To make a list active, right-click its name and select "Set Active Changelist". Its changes are then checked, and all others are not.

A file with its first change goes to the active list. A new block goes to the list of its file, or to the active list if the file is in two lists. A commit takes everything that is checked, also from other lists.

If a file has blocks in two lists, it has a row in each of them. The diff shows checkboxes only for the blocks of the row that you selected. The other blocks are gray. "Revert..." on such a row takes back only its blocks.

If you edit a line between two blocks of different lists, they become one block. It goes to the active list and is not checked. A yellow text above the diff tells you this.

If a commit empties a list, the list disappears. The active list and the first list always stay. During a merge, a rebase, a cherry-pick, or a revert, you do not see the lists. They come back after it.

## Change the history

These actions are in the right-click menu of the log. They work on the commits of the current branch.

- "Edit Commit Message..." changes the message of a commit, also of an older one.
- "Squash Commits..." makes one commit from several commits that are next to each other.
- "Drop Commit..." removes a commit and its changes.
- "Reset Current Branch to Here..." moves the branch to a commit. You can keep or discard the changes.

To select several commits, hold Ctrl or Shift, and click them.

![Three selected commits in the log](images/several-commits.png)

![The squash dialog with three messages](images/squash.png)

Before a squash, you can edit the text of all messages.

If a commit is already on a remote branch, the app warns you, because you then need a force push. The app does not change commits that a [protected branch](#settings) on the remote has. It also does not change the commits before a merge commit.

If a drop has conflicts, solve them as in a rebase.

### Compare

To compare two commits, select both, and then select "Compare" in the right-click menu. To compare a branch or a tag with the current branch, right-click it and select "Compare with Current". The details beside the log show the different files.

## Patch files

A patch is a text that describes changes. Use it to give a change to another person, or to move it to another copy of the repository, without a push.

To create a patch, right-click one of these, and select "Create Patch...":

- a file, a folder, or a changelist in the Commit tab
- a commit in the log

To create a patch of everything that is checked, open the menu with the name of the repository. Then select "Create Patch from Checked Changes...".

"Copy as Patch to Clipboard" is next to each of these entries. Use it to paste the patch into a chat or an email.

To apply a patch, open the same menu, and select "Apply Patch..." or "Apply Patch from Clipboard". The changes go to the active changelist, and the app does not commit them. If one part of the patch does not fit, no file changes.

The patch of a commit contains the name and the email address of its author.

## Ignore files

To ignore an unversioned file or folder, right-click it and select "Add to .gitignore". If only you want to ignore it, select "Add to .git/info/exclude". Git does not commit this second file.

## Author and sign-off

Click the gear above the message box.

- "Author" sets another author for the next commit only. Type `Name <email>`, or select a known author from the list. The name is visible above the "Commit" button until the commit is done.
- "Sign-off commit" adds the line `Signed-off-by` with your own name to each message. It stays on for this repository until you turn it off.

## Repositories and remotes

These commands are in the menu with the name of the repository, at the top left.

- "Clone..." gets a repository from a URL, with its submodules. You select the parent folder. The app takes the name of the new folder from the URL, and you can change it.
- "Create Repository..." starts a repository in a folder. Your files in it do not change.
- "Manage Remotes..." shows the remotes. You can add, edit, and remove them. The app fetches from each new URL.

If you cancel a clone, the app deletes the new folder.

## Settings

To open the settings, open the menu with the name of the repository, and select "Settings...".

- "Theme" changes the colors of the app. "Sync with Windows" follows the mode that Windows uses for apps.
- "Changes for the commit message" selects how Claude Code gets your changes. See [Generate a commit message](#generate-a-commit-message).
- "Protected branches" are the branches that a force push cannot replace. Put `;` between the names. `*` stands for any text, so `release/*` protects all release branches. An empty field protects no branch.

The theme and the choice for the commit message apply to all repositories. The protected branches apply only to the open repository.

![The light theme](images/light.png)

## See the Git commands

To see the Git commands that the app ran, click "Console" above the log. It shows the output too, and it hides passwords in addresses.
