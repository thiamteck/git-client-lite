# Manual checklist

Do these tests with the release build before each release. Use throwaway repositories.

## Start

- Start the app in the root of a repository, in a subfolder, and in a plain folder.
- Start it without an argument. It opens the last repository.
- Start it with a `PATH` that has no `git`. The window shows the download address.
- Drag each border, resize the window fast, and maximize it. The editor fills its area.
- Move the window to a monitor with another scale.
- Open the repository menu above the editor. A click outside closes it.
- Open the About window. It shows the version, the Slint credit, and the Scintilla license.

## Commit tab

- Commit some of the changed files. The other files stay changed.
- Commit an unversioned file, a renamed file, and a deleted file.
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
- Open a merge with a conflict. The banner appears, and Commit is off until each file is resolved.
- Resolve a merge so that no file changes. Commit is on.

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

## Branches and remotes

- Switch to a local branch and to a remote branch.
- Change a file, and then switch to a branch with another version of it. The Git output appears.
- Create a branch with a bad name. The window stays open and shows the error.
- Fetch, pull, and push. The numbers beside Pull and Push are correct.
- Push a new branch.
- Pull a branch that has new commits on both sides. The app says that it cannot merge.
- Push to a remote that has new commits. The Git output appears.
- Fetch from an address that does not answer, and cancel. No `git` process stays.

## Right-click menu

- Import the install file as the README shows.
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
- With a normal repository open, private memory is at most 60 MB.
