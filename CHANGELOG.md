# Changelog

This file lists the changes that you can see in each version of Git Client Lite. The newest version is first.

## 0.11.0 (2027-01-02)

Claude Code can write the commit message.

### Commit and diff

- Generate a short commit message from the checked changes, in the style of your earlier commits. You need Claude Code on your computer, and you must be signed in to it.
- In the settings, select if Claude Code gets the Git diff or the list of files.
- The gear for the commit options is now at the right edge of its row.

## 0.10.0 (2027-01-02)

You can drag changes to another changelist, and solve the conflict of a submodule.

### Changelists

- Drag a file or a folder to another changelist.

### Merge

- Solve the conflict of a submodule with "Accept Yours" or "Accept Theirs". The app shows both commits, and it does not delete your work in the submodule.

## 0.9.0 (2027-01-02)

You can work on two branches at the same time with worktrees, and see a diff in one column.

### Worktrees

- Create a worktree from a branch in the list beside the log. It opens in a new window.
- See, open, and delete worktrees with "Worktrees..." in the repository menu. The app does not delete your changes, and it names the ignored files first.
- If you switch to a branch that another worktree uses, the app offers to open that worktree.
- All worktrees of a repository share the favorite branches, the protected branches, and the sign-off line.

### Commit and diff

- See and edit a diff in one column with "One Column" above the diff.

## 0.8.0 (2027-01-01)

You can see the history of some lines, create and apply patch files, protect your own branches, and use a light theme.

### Log

- See the commits that changed some lines with "Show History for Selection" in the right-click menu of a file or a diff.

### Patch files

- Create a patch from a file, a folder, a changelist, the checked changes, or a commit. Save it, or copy it to the clipboard.
- Apply a patch from a file or from the clipboard. The app applies the complete patch or nothing.

### Settings

- Select a dark theme, a light theme, or the mode of Windows.
- Change the list of branches that do not allow a force push. Before, these were always `main` and `master`.

## 0.7.0 (2027-01-01)

You can put changes into changelists, edit a file in the diff, commit single lines, and see the Git commands that the app runs.

### Changelists

- Put files, folders, and single blocks into named lists, and commit each list separately.
- Make a list active. New changes go into it, and only its changes are checked.

### Commit and diff

- Edit a changed file on the right side of the diff. The app saves the edit automatically.
- Commit single lines of a block with "Split Chunks and Include Selected Lines into Commit" in the right-click menu of the diff.
- Set another author for one commit, and add a sign-off line, with the gear above the message box.
- Press Ctrl+Space to change the checkbox at the cursor. On the right side, Space now writes a space.

### Branches

- Mark a branch as a favorite with its star in the branch menu. Favorites come first.

### Pull and push

- Let the app remember your choice between merge and rebase.

### Console

- See the Git commands of each action, and their output, in the "Console" tab beside the log.

## 0.5.0 (2027-01-01)

You can change the history of a branch, compare two commits, and clone a repository in the app.

### Change the history

- Edit the message of an older commit, squash commits, and drop commits.
- Reset the current branch to a commit, and keep or discard the changes.
- Compare two commits, or a branch with the current branch.
- Select several commits in the log with Ctrl or Shift.

### Commit and diff

- Select an earlier commit message with "History" above the message box.
- Hide changes of spaces and empty lines in the diff with "Ignore Spaces".
- Add an unversioned file or folder to `.gitignore` or `.git/info/exclude` with the right-click menu.

### Repositories

- Clone a repository, or create one in a folder.
- Add, edit, and remove remotes with "Manage Remotes...".

### Fixed

- A rebase does not overwrite a file that Git ignores. The app stops and names the file.
- A rebase keeps empty lines in the messages of commits without conflicts.
- Names and messages are correct with the Git settings `i18n.commitEncoding`, `i18n.logOutputEncoding`, and `log.showSignature`.
- The app asks before it closes during a Git command.
- Two open windows keep one common list of recent repositories.
- A failed commit shows the reason directly below the command, and not below the complete message.
- After a refresh, the log still shows the details of a selected commit that is older than the first 5,000.

## 0.4.0 (2026-12-31)

You can commit parts of a file, see the commits before a push, and rebase a branch in the app.

### Parts of a file

- Commit only some blocks of a file. Each block in the diff has a checkbox.
- Revert one block with the arrow beside it.
- See the changed words in a line in a stronger color.

### Push and pull

- "Push" shows the commits and their files before they go out.
- "Force Push..." replaces commits on the remote. If another person pushed in the meantime, Git refuses. The branches `main` and `master` do not allow it.
- If both sides have new commits, "Pull" asks you to merge or to rebase. A refused push asks the same question.
- If the remote is only an address, or if the target of a push is not clear, the app shows an error. Push in a terminal then.

### Rebase

- Rebase the current branch onto another branch.
- Solve the conflicts of a rebase in the same three panes as a merge. "Yours" is always your own commit.
- Continue a rebase, skip a commit, or go back to the state before the rebase.
- Finish a rebase that you started in a terminal.

### Fixed

- If a tag has the same name as the branch, a push still uses the correct branch.

## 0.3.0 (2026-12-31)

You can search the history, and work with branches, tags, stashes, and single commits.

### Find things

- Search the log by text or hash, and filter it by author, path, and date.
- See the history of one file, also from before a rename.
- See who changed each line of a file with "Annotate".

### Branches, commits, and stash

- Rename or delete a branch, and start a new branch from a branch or a commit.
- Create, push, and delete tags.
- Cherry-pick or revert a commit, and undo the last commit.
- Put your open changes away in the new Stash tab, and apply them later.
- Solve the conflicts of a cherry-pick, a revert, and a stash in the app.

### Changed

- If there is nothing to merge, the app tells you.

## 0.2.0 (2026-12-30)

You can merge branches and solve conflicts in the app.

- Start a merge with "Merge into Current..." in the branch menu.
- If both sides have new commits, "Pull" asks before it merges.
- Solve a conflict in three panes: your version, the result, and their version.
- Accept one version of a whole file, also for deleted and binary files.
- Stop a merge with "Abort Merge...". Your changes in other files stay.

## 0.1.0 (2026-12-25)

This is the first release.

- Check the files that you want, and commit them. There is no staging step.
- View changed files in a folder tree or in a flat list.
- View side-by-side diffs, and open any file in the repository.
- View the history of local and remote branches.
- Fetch, pull, push, and switch branches.
- Open a folder from the right-click menu of Windows.
