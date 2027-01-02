# Manual checklist

Do these tests with the release build before each release. Use throwaway repositories.

## Start

- Start the app in the root of a repository, in a subfolder, and in a plain folder.
- Start it without an argument. It opens the last repository.
- Start it with a `PATH` that has no `git`. The window shows the download address.
- Drag each border, resize the window fast, and maximize it. The editor fills its area.
- Move the window to a monitor with another scale.
- Open the repository menu above the editor. A click outside closes it.
- Open a repository in each of two windows, and close both. The repository menu then lists both.
- Open the About window. It shows the version, the Slint credit, and the Scintilla license.

## Commit tab

- Commit some of the changed files. The other files stay changed.
- Commit an unversioned file, a renamed file, and a deleted file.
- Commit with a slow hook, and close the window before the commit ends. The app asks first.
- Clear the checkbox of a folder, and commit. The files in that folder stay changed.
- Close and open a folder with a click on its arrow, and with the Left and Right keys.
- Use the "Tree" button. The Commit tab and the files of a commit in the log change to a flat list. The choice stays after a restart.
- Type a message, open another repository, and return. The message is still there.
- Commit with a hook that fails. The Git output appears, and the message stays.
- Select Amend, and clear it. The typed text returns.
- Amend a pushed commit. The app asks first.
- Revert a file. The app asks first.
- Press Ctrl+Enter in the message box. It commits.
- Use "Commit and Push".
- Add a tracked file to `.gitignore`, run `git rm --cached` for it, and commit. Git deletes it from the repository, and it stays on disk.
- Rename a file with `git mv`, and create a new file at the old path. The commit has only the rename. Revert does not change the new file.
- Open another repository while a slow hook runs. The app refuses.
- With Claude Code on the computer, generate a commit message with both values of the setting. The message fits the earlier commits, and no commit exists yet.
- Put the mouse on the star icon and wait. Its name appears over the message box, and disappears when the mouse leaves.

## Merge

Use a merge with these conflicts: a normal text, a file with CRLF line ends and Chinese text, a deleted file, and a binary file.

- Start it with "Merge into Current..." in the branch menu. The banner and the group "Conflicts" appear, as a tree and as a flat list. Commit is off.
- Type in the result pane. The left and right panes accept no text, and equal lines stay at the same height.
- Click each block button. One Ctrl+Z takes back one button.
- Press F7 and Shift+F7. They go to the open conflicts.
- Type in the result, switch to another program, and return. The text, the cursor, and Undo stay.
- Type in the result, select another file, and return. The text is still there.
- Type in the result, and close the window. The app asks first.
- Edit a conflicted file in another program, and use Apply or Accept. The app asks first.
- Use Apply while a conflict is still open. The app asks first.
- Use a merge with a conflict in a submodule. Accept each side once. The folder of the submodule is then at this commit.
- Solve each file. Commit turns on, and the commit has two parents.
- Resolve a merge so that no file changes. Commit is on.
- Abort a merge. The files and the message box are as before.

## Files and diff

- Open an unmodified file, a modified file, and an image.
- Open Chinese text in UTF-8.
- Open a file with a change in line 1. The gap above it is correct.
- Press F7 and Shift+F7 in the editor and in the main window.
- Press Ctrl+F. Search with Enter and Shift+Enter. A text without a match turns the border red. Escape closes the bar.
- Filter the files by name.

## Log

- Compare the graph with `git log --graph --oneline --all` in a repository with merges and tags.
- Scroll to the end of a repository with more than 10,000 commits.
- Open the diff of a changed, a renamed, and a deleted file.
- Use "Show File at This Commit".

## Console

- Commit, pull, and push, and open the "Console" tab. It shows the commands and their output, with the newest action at the bottom.
- Fetch from a remote with a password in its URL. The console does not show the password.

## Find things

- Type in each filter, also `[`, `*`, and `--all`. The list changes after a short pause. Enter searches immediately.
- Use two filters and a date, and then click another branch. The filters stay.
- Search for a text that no commit has. "No commits match." appears. Escape empties the field, and "Clear" empties all fields.
- Search for the first eight digits of a hash.
- With a filter, press F5 and open another repository. F5 keeps the filter, and the other repository starts without one.
- Use "Show History" in the Commit tab, in the Files tab, and on a file of an old commit. Use a file with two renames, and click each commit.
- Close the history with its button and with a click on a branch. The earlier filters return.
- Use "Annotate" on a file with a local change. Click a line, and then a line that is not committed.
- Turn on a filter, and click an annotation of a hidden commit. Its details appear.
- With annotations, commit in another program and press F5.
- Click several files fast with "Annotate" on. The annotations always belong to the visible file.
- Merge a branch that is already merged. The message "Nothing to merge" appears.

## Branches and remotes

- Switch to a local branch and to a remote branch.
- Change a file, and then switch to a branch with another version of it. The Git output appears.
- Create a branch with a bad name. The window stays open and shows the error.
- Fetch, pull, and push. The numbers beside Pull and Push are correct.
- Push a new branch.
- Pull a branch that has new commits on both sides. The app asks "Merge" or "Rebase". Try both.
- Push to a remote that has new commits. The app asks the same question, and then pushes again.
- Click a file in the push window. Its diff is visible in the main window.
- Amend a commit that is on the remote, and use "Force Push...". The app lists the commit that it removes.
- Open the push window, push to the same branch from another folder, and then use "Force Push...". Git refuses.
- Open the push window on `main`. "Force Push..." is off.
- Fetch from an address that does not answer, and cancel. No `git` process stays.

## Rebase

- Rebase a branch with a conflict in its first and its last commit. The banner shows the correct step and commit.
- Compare the panes with the commit. "Yours" has the text of your commit.
- Use "Skip Commit..." and "Abort Rebase...". Both ask first.
- Rebase with an open change in another file. The change is there again after the rebase, and after an abort.
- Rebase with an open change that does not fit. The app tells you, and the Stash tab has a copy.
- Rebase commits that are on a remote. The app asks first.
- Start a rebase with a conflict in a terminal, and finish it in the app.
- Start a rebase while another program locks a file with an open change. The app shows the error, and the Stash tab has the change.

## Branches, tags, and commits in the log

- Use each entry in the menu of a local branch, of a remote branch, of a tag, and of a commit.
- Rename a branch that has an upstream branch, and push it. The remote then has both names.
- Delete a branch that has its own commits. The app asks first, and the number of commits is correct.
- Push a tag to a real remote. Do this only where a new tag starts no release.
- Delete the tag, and fetch. The tag comes back.
- Cherry-pick a commit twice. The message "Nothing to cherry-pick" appears.
- Cherry-pick and revert with an open change in the same file. The Git output appears, and the change stays.
- Undo a commit, and commit again. The message and the files are the same as before.
- Undo a commit that is on the remote. The app refuses.
- Use a repository without commits, and a repository with a detached `HEAD`. No entry fails without a message.

## Stash

- Stash with and without unversioned files. The files disappear from the disk, and they come back with "Apply".
- Open a stash, and click a changed file, a new file, and a deleted file.
- Apply a stash while one of its files has an open change. The app refuses and names the file.
- Add a stash in a terminal while the menu is open, and select "Drop...". The correct stash is gone.

## Parts of a file

- Clear one of three blocks, and commit. The commit has only the other two, and the file on the disk does not change.
- Look at the dash of the file, its folder, and its group. A click on the dash checks all blocks. A second click clears them.
- Change the file in another editor while one block is not checked. The choice stays, and a new block is not checked.
- Edit a checked block in the app while another block is not checked. The edited block stays checked.
- Delete the first line of a file. Its checkbox is above the first line, and it works.
- Commit one block while a hook stops the commit. The staged files and the file on the disk stay as they are.
- Revert one block, and then the last one. The file disappears from the list.
- Revert a block in a file with Windows and Unix line ends. The other lines do not change, or the app refuses.
- Change the file while the question about the revert is open. The app refuses.
- Press F7, and then Ctrl+Space. The checkbox of that block changes. On the left side, Space does the same.
- Select two lines in the middle of a block, right-click them, and select "Split Chunks and Include Selected Lines into Commit". Only these lines are checked, and the commit has only them.
- Do the same on the left side with deleted lines. Their checkboxes are on the left side.
- Select "Join Lines" in a split block. The block has one checkbox again.
- Right-click at the edge of the screen, and press the menu key. The complete menu is visible both times.

## Edit in the diff

- Type on the right side, and wait. The file on the disk changes, and the blocks and the list follow.
- Type without a pause in a file with 10,000 lines. The editor does not stop.
- Type Chinese text with an input method. The save does not stop the input.
- Type, and click "Commit" immediately. The commit has the edit.
- Type, and change the same file in another program before the save. The app asks, and no text is lost.
- Edit a file with Windows line ends. Git shows only the changed lines.
- Make the file read-only, and type. The title shows "Not saved", and the app asks before it opens another file.
- Close the window directly after an edit. The file has the edit.
- Start a merge or a rebase. The diff has no checkboxes and no arrows.
- Move the window to a monitor with another scale. The checkboxes have the size of the text.
- Do the same with "One Column". The old lines have the size of the text, and the symbols are beside their blocks.

## Conflicts of other operations

- Cherry-pick, revert, and apply a stash with a conflict. The Commit tab opens, and the banner names the operation.
- Solve the conflicts and commit. Other open changes are not in the commit.
- Abort a cherry-pick and a revert. Other open changes stay.
- Restart the app during a cherry-pick. The menu entries for a second operation are off.

## Change the history

- Click in a diff, and then hold Ctrl and click a commit in the log. Both commits are selected.
- Edit an older message, squash two commits, and drop a commit. The open changes stay.
- Drop a commit that causes a conflict. The Commit tab shows the rebase, and "Abort Rebase..." brings all commits back.
- Reset the branch in each of the three ways.
- Compare two commits, and a branch with the current branch.

## Daily helpers

- Select some blocks of a file, turn "Ignore Spaces" on and off, and commit. The commit has only the checked blocks.
- With Amend on, select a message from "History". Turn Amend off. The text from before Amend is back.
- Add a file with `[` in its name, and a folder, to `.gitignore`. Both leave the list.

## Changelists, author, and favorites

- Drag a file and a folder to another list with a real mouse, at 100% and at 150% scale. The gray rows with the blue bar are the target.
- Drag to the edge of a long list. The rows scroll.
- Put two blocks of one file into two lists, and commit one of them. The other one stays in its list.
- Do a pull with a rebase while two lists have changes. The lists are the same after it.
- Open the repository in two windows, and move a file in one of them. Press F5 in the other one. It shows the same lists.
- Commit with another author and a sign-off line. The log shows that author.

## Repositories and remotes

- Clone a private repository. The sign-in window appears, and the clone opens.
- Clone a large repository, and cancel. The new folder is gone.
- Create a repository in a folder with files, and in a folder inside another repository.
- Add a remote, change its name, and remove it.
- Create a worktree on a removable drive, and disconnect the drive. The list of worktrees says "missing". Connect the drive again without a delete: the worktree works.

## Settings

- Select the theme "Sync with Windows". While the app is open, change the mode for apps in the Windows settings. All colors and the title bar change.

## Right-click menu

- Import the install file as [development.md](development.md) shows.
- Use the entry on a folder, inside a folder, on a drive, and inside a drive root.
- Import the uninstall file. The entries are gone.

## Installer

Build it with `packaging\build.ps1 -OutDir <empty folder>`. Use `/VERYSILENT /SUPPRESSMSGBOXES` for the silent tests.

- Install into a folder with a space and Chinese characters in its name. Windows asks for no administrator rights.
- Use the three right-click entries.
- Install silently while the app runs. The installer returns an error, the app stays open, and the exe does not change.
- Close the app and install again.
- Install again with the task for the right-click menu turned off. The entries are gone.
- Uninstall while the app runs. A message appears, and nothing changes.
- Uninstall. The program, the Start menu entry, and the right-click entries are gone. `%APPDATA%\git-client-lite` stays.
- Start the app on a computer without the Visual C++ runtime.

## Size

- The program is at most 20 MB.
- In a repository with 60,000 commits, each filter shows its result in at most 2 seconds.
- With a normal repository open, private memory is at most 60 MB.
