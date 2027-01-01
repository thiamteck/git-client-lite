# Git Client Lite

**A small Git client for Windows, inspired by the Git client of IntelliJ IDEA.** Check the files that you want, and commit them. There is no staging step.

- The Commit tab groups files into "Changes" and "Unversioned Files".
- You can commit only some blocks or lines of a file, and revert a single block.
- You can edit a changed file directly in the diff.
- The Files tab opens every file, also files without changes.
- The diff and the file view use Scintilla, the engine of Notepad++.
- The log shows the history of local and remote branches. You can filter it by text, author, path, and date.
- You can see the history of one file, and who changed each line.
- Fetch, pull, push, and branch switches are in the top bar.
- You see the commits before a push, and you can do a safe force push.
- You can merge or rebase a branch, and solve conflicts in three panes: yours, result, and theirs.
- You can create, rename, and delete branches, and create, push, and delete tags.
- You can cherry-pick a commit, revert a commit, and undo the last commit.
- You can edit an older commit message, squash or drop commits, and reset the branch.
- You can compare two commits or two branches.
- You can clone and create repositories, and manage remotes.
- The Stash tab puts your open changes away, and brings them back later.

![The Commit tab with checked files, a diff, and the log](docs/images/commit.png)

## Commit a part of a file

A block is a group of changed lines that are next to each other. In the diff of a changed file, each block has a checkbox and an arrow.

- To leave a block out of the commit, clear its checkbox. The file in the list then has a dash.
- To take all blocks again, click the dash.
- To discard one block, click its arrow. The app asks first, because you cannot undo this.
- To change the checkbox at the cursor with the keyboard, press Ctrl+Space.

If the file changes on the disk, the app keeps your choice for the blocks that are still there. New blocks are not checked. If you edit a checked block in the app, it stays checked. A stronger color shows the changed words in a line.

To commit only some lines of a block, select them, and right-click the selection. Then select "Split Chunks and Include Selected Lines into Commit". Each line of the block now has its own checkbox. "Join Lines" in the same menu makes one block again. If you change a line of the block, the split is gone.

During a merge, a rebase, a cherry-pick, or a revert, you can commit only complete files.

![A diff with one block that is not checked](docs/images/blocks.png)

## Edit in the diff

The right side of the diff of a changed file is an editor. The app saves your edit after a short pause, and also before each action, such as a commit. There is no save command.

If another program changed the file in the meantime, the app asks which text to keep. If a save is not possible, the title shows "Not saved", and the text stays in the editor.

## Small helpers

- To hide changes of spaces and empty lines, click "Ignore Spaces" above the diff. While it is on, you cannot select blocks. A commit still has all changes that you checked before.
- To use an earlier commit message again, click "History" above the message box, and select the message.
- To ignore an unversioned file or folder, right-click it and select "Add to .gitignore". If only you want to ignore it, select "Add to .git/info/exclude". Git does not commit this second file.
- To see the Git commands that the app ran, click "Console" above the log. It shows the output too, and it hides passwords in addresses.

## Find things

- To find a commit, type in the fields above the log. The first field accepts a part of the message or a hash.
- To see all commits of a file, right-click the file and select "Show History". The list also has the commits before a rename.
- To see who changed each line, right-click the file and select "Annotate". Click an annotation to see its commit.

![Order.java with annotations, and its history in the log](docs/images/annotate.png)

## Merge a branch

1. Open the branch menu, and select "Merge into Current...". Then select the branch.
2. Select a file under "Conflicts". The pane in the middle is the result, and you can edit it.
3. For each conflict, click "Take Yours", "Take Both", or "Take Theirs".

   ![A conflict in three panes, with a button for each side](docs/images/merge-conflict.png)

4. Click "Apply". This writes the file and marks it as resolved.

   ![The same file after a click on Take Yours](docs/images/merge-solved.png)

5. After the last file, click "Commit".

"Accept Yours" and "Accept Theirs" take one version of the whole file. "Abort Merge..." stops the merge.

## Rebase a branch

A rebase moves the commits of the current branch onto another branch.

1. Open the branch menu, and select "Rebase Current onto...". Then select the branch.
2. If a commit has conflicts, solve its files as in a merge.
3. Click "Continue". The app then goes to the next commit.

![A rebase that stopped at the first commit, with a conflict in three panes](docs/images/rebase.png)

"Skip Commit..." leaves the current commit out of the branch. "Abort Rebase..." goes back to the state before the rebase.

"Yours" is always your own commit. Git uses the opposite names during a rebase.

The app puts your open changes away during the rebase, and restores them after it. If they do not fit, a copy stays in the Stash tab.

You can also finish a rebase that you started in a terminal. Only the old type `git rebase --apply` still needs the terminal.

## Push and pull

![The push window with two commits and the files of one of them](docs/images/push.png)

### Push

"Push" shows the commits before they go out. Click a file to see its diff in the main window. Then click "Push" again.

If the remote branch has commits that your branch does not have, you can select "Force Push...". It replaces those commits, for example after a rebase. If another person pushed in the meantime, Git refuses. The branches `main` and `master` do not allow a force push.

### Pull

If both sides have new commits, "Pull" asks you to merge or to rebase. To keep your choice, select "Do not ask again". To change it later, right-click "Pull". If the remote refuses a push because of new commits, the app asks the same question.

## Branches, commits, and stash

- To act on a branch or a tag, right-click it in the list beside the log.
- To start a branch or a tag at a commit, right-click the commit in the log. This menu also has "Cherry-Pick", "Revert Commit", and "Undo Commit".
- To put all open changes away, open the Stash tab and click "Stash Changes...".
- To see the files of a stash, click the stash. To bring its changes back, right-click it and select "Apply".

![The Stash tab with an open stash, and the diff of one of its files](docs/images/stash.png)

"Cherry-Pick" copies one commit to the current branch. "Revert Commit" makes a new commit that takes back an old one. "Undo Commit" removes the last commit and keeps its changes. If a remote branch already has the commit, the app refuses.

If one of these actions has conflicts, solve them in the Commit tab, as after a merge. A stash stays in the list until you drop it.

## Change the history

These actions are in the right-click menu of the log. They work on the commits of the current branch.

- "Edit Commit Message..." changes the message of a commit, also of an older one.
- "Squash Commits..." makes one commit from several commits that are next to each other.
- "Drop Commit..." removes a commit and its changes.
- "Reset Current Branch to Here..." moves the branch to a commit. You can keep or discard the changes.

To select several commits, hold Ctrl or Shift, and click them.

![Three selected commits in the log](docs/images/several-commits.png)

![The squash dialog with three messages](docs/images/squash.png)

Before a squash, you can edit the text of all messages.

If a commit is already on a remote branch, the app warns you, because you then need a force push. The app does not change commits that `main` or `master` on the remote has. It also does not change the commits before a merge commit.

If a drop has conflicts, solve them as in a rebase.

### Compare

To compare two commits, select both, and then select "Compare" in the right-click menu. To compare a branch or a tag with the current branch, right-click it and select "Compare with Current". The details beside the log show the different files.

## Repositories and remotes

These commands are in the menu with the name of the repository, at the top left.

- "Clone..." gets a repository from a URL, with its submodules. You select the parent folder. The app takes the name of the new folder from the URL, and you can change it.
- "Create Repository..." starts a repository in a folder. Your files in it do not change.
- "Manage Remotes..." shows the remotes. You can add, edit, and remove them. The app fetches from each new URL.

If you cancel a clone, the app deletes the new folder.

## Requirements

- Windows 10 or 11
- Git 2.34 or later in `PATH`

## Install

Download the installer from the [latest release](https://github.com/thiamteck/git-client-lite/releases/latest). It installs the app for your user, without administrator rights, and it can add the right-click entry.

The installer is not signed, so Windows can show a SmartScreen warning. Compare the file with `SHA256SUMS.txt` of the release. If the hash is the same, select "More info", and then "Run anyway".

You can also use [Scoop](https://scoop.sh):

```powershell
scoop bucket add git-client-lite https://github.com/thiamteck/git-client-lite
scoop install git-client-lite/git-client-lite
```

Scoop does not add the right-click entry by itself. See [Right-click menu](#right-click-menu).

## Build

Install [mise](https://mise.jdx.dev) and the C++ build tools of Visual Studio. Then run these commands in this folder:

```powershell
mise install
mise exec -- cargo build --release
```

mise puts the build files in `.cargo-target\git-client-lite` in your user profile, not in this folder. The program is in the subfolder `release`. Give it a folder to open that repository:

```powershell
& "$env:USERPROFILE\.cargo-target\git-client-lite\release\git-client-lite.exe" C:\path\to\repository
```

## Right-click menu

The entry "Open Folder in Git Client Lite" opens a folder or a drive in the app. On Windows 11, it is under "Show more options".

### Installer

If you keep the option for the right-click menu selected, the installer adds the entry. The uninstall removes it.

### Scoop

Run this command once after the install. `scoop uninstall` removes the entry.

```powershell
reg import "$(scoop prefix git-client-lite)\install-context.reg"
```

### Your own build

Run these commands in the folder of this project:

```powershell
$exe = "$env:USERPROFILE\.cargo-target\git-client-lite\release\git-client-lite.exe"
$text = (Get-Content packaging\install-context.reg -Raw).Replace('$app_path', $exe.Replace('\', '\\'))
$text | Out-File "$env:TEMP\git-client-lite.reg" -Encoding unicode
reg import "$env:TEMP\git-client-lite.reg"
```

To remove the entry, run this command:

```powershell
reg import packaging\uninstall-context.reg
```

If you use the zip, run the same commands in the folder of the zip files. Set `$exe` to the full path of `git-client-lite.exe` there, and leave out `packaging\`.

## Tests

```powershell
mise exec -- cargo test
```

The window tests operate the release build as a user does. Each test has its own invisible desktop, so nothing appears on your screen. They need Git for Windows, and all of them together take about 8 minutes:

```powershell
mise exec -- cargo build --release
powershell -ExecutionPolicy Bypass -File tests\window\run.ps1
```

To run only some tests, add their names, for example `merge rebase`. The names are the files in `tests\window\cases`.

Before a release, also do the tests in [docs/manual-checklist.md](docs/manual-checklist.md).

## Changes

The [changelog](CHANGELOG.md) lists the changes of each version.

## License

The code of Git Client Lite has the [MIT license](LICENSE).

The app uses [Slint](https://slint.dev) under its royalty-free license, and [Scintilla and Lexilla](https://www.scintilla.org). The About window shows the Scintilla license.

IntelliJ IDEA is a product of JetBrains. This project has no connection to JetBrains.
