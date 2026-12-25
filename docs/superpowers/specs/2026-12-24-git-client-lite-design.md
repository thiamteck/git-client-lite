# Git Client Lite: design

Date: 2026-12-24. Status: draft, waiting for approval.

Items marked "(call)" are decisions that the author made. The owner did not state them.

## Intent

The owner likes the Git client in IntelliJ IDEA. It groups files into "Changes" and "Unversioned Files", and it commits the checked files without a staging step. Rebased offers that client as a standalone program, but it takes about 1 GB on disk. Git Client Lite gives the same daily workflow in a small native program.

Daily use, in the owner's words: view the diff, check the files, commit, and view the history of local and remote branches. The owner seldom merges.

## Goals

- Commit checked files without a visible staging step.
- Show side-by-side diffs, and show any file in the repository, modified or not.
- Show the history of local and remote branches with a graph.
- Look and behave as close to IntelliJ as is practical.
- Open a folder from the Windows right-click menu.
- Install through Scoop and winget.
- Stay light: one exe of at most 20 MB, and at most 60 MB of private memory with a normal repository open. (call)

## Non-goals for the first version

- Merge screen (stage 3, designed below), interactive rebase, stash, cherry-pick, tag management.
- Staging, or committing single lines of a file.
- GitHub and GitLab features.
- Editing files.
- Word-level highlights inside a changed line, a light theme, and log text search. (call)
- macOS and Linux.

## Anti-goals

- No WebView, .NET, or Java. The app code is not C++.
- The app never hides what Git reported. A failed command shows the Git output.
- The app always asks the user before it discards file content.

## Approaches

| Approach | Trade-off | Result |
|---|---|---|
| Rust, Slint, software drawing | 9.4 MB exe and 7 MB private memory in a test. Needs a style close to IntelliJ | Chosen by the owner |
| Rust, egui | 4.8 MB exe, 45 MB private memory with OpenGL, 275 MB with its default renderer | Not chosen |
| Tauri, .NET, Java, C++ | Rejected by the owner | Not chosen |
| Go | Memory safe, but its desktop UI libraries are weaker | Not chosen |

| Editor engine | Trade-off | Result |
|---|---|---|
| Scintilla, the engine of Notepad++ | C++ inside the exe. Gives syntax colors, fast large files, and real editing for the merge stage | Proposed by the owner, passed a test |
| Own viewer in Slint | Rust only. Needs a full text editor for the merge stage | Not chosen |

The Scintilla test used an 11.1 MB exe. It used 11 MB of private memory with a small diff, and 37 MB with a 100,000-line diff.

## Screen layout

```
 repo v   branch v                       Fetch  Pull  Push
+-- Commit | Files --------+-- Diff: File1.java ----------+
| [x] Changes (3)          |  old           |  new        |
|     [x] File1.java  src  |  12 foo()      |  12 bar()   |
| [ ] Unversioned Files (2)|                |  13 baz()   |
| [ ] Amend                |                |             |
| Commit message...        |                |             |
| [Commit] [Commit & Push] |                |             |
+-- Log -------------------+------------------------------+
| Local      | o  Fix login     main  you  | Changed files |
|   main     | |\ Merge feature      ann  |   File1.java  |
| Remote     | | o Add test         ann   |   File2.java  |
|   origin   | o  Initial           you   | Full message  |
+------------+-----------------------------+--------------+
```

The user can drag the borders between the panels and can hide the Log panel. The app uses the colors of the IntelliJ dark theme. (call)

## Behavior

### Open a repository

- The command is `git-client-lite.exe [folder]`. The app finds the repository root with `git rev-parse --show-toplevel`.
- Without a folder, the app opens the last repository. If there is none, it shows the list of recent repositories and an Open button.
- If the folder is not in a repository, the app says so and offers the same list.
- Each start opens its own window. (call)
- If `git` is missing or older than 2.34, the app says so and gives the download address. (call)
- The repository menu lists recent repositories.

### Commit tab

- "Changes" holds tracked files with any difference from `HEAD`. "Unversioned Files" holds untracked files that are not ignored.
- Each group has a checkbox for the whole group. Each file shows its name, with the IntelliJ status colors.
- The files are in a folder tree. The checkbox of a folder is for all files in it. Folders that contain only one other folder share a row with it.
- The "Tree" button changes to a flat list, which shows the folder in gray after the name. The app remembers the choice. The button also changes the file list in the log panel.
- New entries in Changes start checked. New entries in Unversioned Files start unchecked. A refresh keeps the user's choices. (call)
- Git shows a file that was renamed outside Git as one missing file and one unversioned file. If both kinds exist, missing files start unchecked. This prevents a commit that only deletes the old name. (call)
- A click on a file shows its diff against `HEAD`. An unversioned file opens in the plain view.
- The right-click menu has Revert for changed files. The app asks the user first. A reverted new file becomes unversioned and stays on disk. (call)
- Commit needs a message and at least one checked file. Amend loads the last message and also allows a commit with no checked files.
- Amend of a commit that is already on the upstream branch shows a warning first. (call)

### Commit command

The app commits the full content of each checked file on disk.

1. For the checked unversioned files, run `git add -N`.
2. Run `git commit --only -m <message>` for the checked paths. If Amend is selected, add `--amend`.
3. If the commit fails, run `git reset` for the paths of step 1 only, and then show the Git output.

Paths go through standard input with `--pathspec-from-file=- --pathspec-file-nul`, and with the global option `--literal-pathspecs`. A renamed file passes both its old path and its new path. If the user staged a file with another tool and leaves it unchecked, it stays staged. Tests in throwaway repositories passed for this, and for renames, deletes, a failed hook, amend, and the first commit.

Two cases fail with `--only` on Windows: a rename that changes only upper or lower case, and a file that was removed from the index but is still on disk. If a checked path is one of these, the app commits through a temporary copy of the index:

1. Copy the index, and set `GIT_INDEX_FILE` to the copy for the commands of steps 2 and 3.
2. Run `git reset`, then `git rm --cached` for the old paths, then `git add` for the new paths.
3. Run `git commit -m <message>`.
4. Delete the copy. If the commit succeeded, run `git reset` for these paths on the real index.

Tests passed for both cases. If the commit fails, the real index does not change.

"Commit and Push" pushes only after a successful commit. A failed push keeps the commit.

### Files tab

- A tree of all tracked and unversioned files, with folders. Ignored files are hidden. (call)
- A box above the tree filters by file name. (call)
- A click opens the file. If the file is modified, the app shows the diff. Otherwise it shows the plain view. A button switches between the two views.

### Diff and file view

- Read-only, with line numbers and syntax colors. The app selects the language from the file name.
- Both sides scroll together. Gaps keep matching lines at the same height.
- F7 and Shift+F7 go to the next and previous change. Ctrl+F searches in the active side.
- If a file has a UTF-16 byte order mark, the app reads it as UTF-16. Otherwise it tries UTF-8, and then the Windows system code page. (call)
- A binary file, or a file above 50 MB, shows a notice in place of its content. (call)

### Log panel

- The left side lists local branches, and remote branches grouped by remote. A click on a branch shows only its history. "All" shows every branch.
- The middle shows the graph, subject, branch and tag labels, author, and date.
- The right side shows the full message and the changed files. A click on a file shows its diff against the first parent.
- The right-click menu of a changed file has "Show file at this commit".
- The app loads 5,000 commits. When the user scrolls to the end, it loads more. (call)

### Branches and remotes

- The branch menu lists local and remote branches. A click switches with `git switch`. A remote branch creates a local tracking branch, or switches to the existing one.
- The branch menu has "New Branch", which runs `git switch -c <name>` from the current commit. Delete and rename are not in the first version. (call)
- Fetch runs `git fetch --all --prune`. (call)
- Pull runs `git fetch`, and then `git merge --ff-only`. Cancel stops only the fetch. If the branches diverged, the app asks before it merges. It never rebases. (call)
- Push runs `git push`. If the branch has no upstream, it runs `git push -u <remote> HEAD`. The app never uses a force push. (call)

### Refresh

Three events refresh the app: the end of one of its own commands, a switch to its window, and the F5 key. It has no file watcher. (call)

### Merge or rebase in progress

Git refuses a partial commit during a merge. The app shows a banner with the state, and a group "Conflicts" with the conflicted files.

- During a merge with open conflicts, Commit is off. The user solves the files in the app, as "Merge (stage 3)" describes. After an edit in another tool, the user selects "Mark as Resolved" in the right-click menu. This runs `git add` for the file. If the file still has conflict markers, the app asks first. (call)
- During a merge without open conflicts, all tracked changes are checked and locked. The message box starts with the message that Git prepared. Commit runs `git add -u` and then `git commit -m <message>`.
- During a rebase, cherry-pick, or revert, Commit is off. The banner tells the user to finish in the terminal. (call)

## Structure

One Rust program that runs the installed `git`. It has no Git library.

| Part | Purpose |
|---|---|
| `git` | Runs `git` and returns the output or the error |
| `status`, `diff`, `log` | Turn Git output into plain data. `log` also computes the graph lanes |
| `editor` | Hosts Scintilla. The only part with `unsafe` code |
| `state` | Recent repositories and window layout, in `%APPDATA%\git-client-lite` |
| `ui` | Slint files, and the code that connects them to the other parts |

- Git commands run on a worker thread, so the window never freezes. Commands that change the repository run one at a time.
- If a newer request replaces an older one, the app ignores the older result.
- Each `git` call uses the `CREATE_NO_WINDOW` flag. In the test, a hidden console made each call about twice as slow.
- Each call sets `GIT_TERMINAL_PROMPT=0`, so that a password question from Git fails and does not hang. Git Credential Manager still shows its own window.
- For SSH questions, such as a key passphrase, each call sets `SSH_ASKPASS` to the `git-askpass.exe` of Git for Windows, and `SSH_ASKPASS_REQUIRE=force`. This is not tested yet, so test it first. (call)
- No call can open a text editor. Each commit command passes its message with `-m`.
- Fetch, pull, and push have a Cancel button.
- Scintilla 5.6.7 and Lexilla 5.5.4 source goes in `vendor/`. The build compiles it into the exe.

## Editor facts from the test

- The editor is a native child window above the Slint window. Slint popups open behind it. Each menu that can overlap the editor must be its own small Slint window. If the menu loses focus, it closes.
- The Slint window is created as see-through. The app must call `DwmEnableBlurBehindWindow` with `fEnable = 0`, or the editor area is transparent.
- A click on the Slint part does not take the keyboard focus back from the editor. The app must call `SetFocus` on the main window on a mouse click.
- Set the font to Microsoft YaHei UI. With the default font, some Chinese characters are missing.
- Gaps use Scintilla annotations, which can only go below a line. Lines added at the top of a file need a gap above line 1. For that case, add one empty line at the start of both sides. Then draw the line numbers as margin text.
- Each editor area accepts one, two, or three panes, and each pane has its own read-only flag. The merge stage needs both.

## Merge (stage 3)

- Start: the branch menu has "Merge into current". Pull then also allows a real merge.
- A click on a file under "Conflicts" opens three panes: yours, result, theirs. Accept Yours, Accept Theirs, and Apply are above the panes. The right-click menu also has both Accept commands. (call)
- For a deleted or binary file, the app shows only a message and the Accept buttons. (call)
- For a submodule, the user solves the conflict in a terminal. The app refuses to accept a side. (call)
- The result starts from `git merge-file -p --diff3` of the three index versions. Only the result pane is editable.
- Each conflict block has buttons to take the left side, the right side, or both.
- Apply writes the file and runs `git add` for it. The app keeps the original encoding and line endings. If it cannot, it refuses the file.
- If a conflict remains, Commit is off. Commit runs `git commit -m <message>`, and the message box starts with the prepared merge message. Abort asks the user first, and then runs `git merge --abort`.
- The app keeps an unfinished result in memory for each file. If one exists, the app asks before the window closes. (call)
- If another program changed the conflicted file, Accept and Apply ask before they overwrite it. The app compares the file with `AUTO_MERGE`, the tree that Git writes for each merge. (call)
- For a rebase, Git swaps the meaning of "yours" and "theirs". The three panes and both Accept commands exist only for a merge. (call)

## Right-click menu

- The text is "Open Folder in Git Client Lite". It appears for a folder and for the empty area inside a folder.
- It uses `Directory\shell`, `Directory\Background\shell`, and `Drive\shell` under `HKEY_CURRENT_USER\Software\Classes`, so it needs no administrator rights. The last key is for drives.
- On Windows 11, such an entry appears under "Show more options" or with Shift+F10. A place in the main menu needs a signed package and a shell extension. That is not in this design.
- A drive root passes a path such as `"C:\"`, in which the backslash escapes the quotation mark. The app must accept this.

## Distribution (stage 2)

- Each release has a zip with the exe, and an Inno Setup installer. The installer works per user, supports a silent install, and adds and removes the right-click entry.
- A GitHub Actions workflow builds both files from a version tag and publishes their hashes.
- Scoop: a manifest in a `bucket` folder of this repository, with `checkver` and `autoupdate`. It follows the Rebased manifest: `.reg` files, and a note that shows the command to add the right-click entry. A request to the Extras bucket can come later.
- winget: a manifest of type `inno`, sent to `microsoft/winget-pkgs`.
- Without a code signing certificate, Windows can show a SmartScreen warning for the installer.
- Scoop and winget need public download addresses. The owner chose the public repository `github.com/thiamteck/git-client-lite` and the MIT license.
- Slint is used under its royalty-free license, which requires the Slint credit in an About window. The Scintilla license notice ships with the app.

## Stages

1. The app as described, with `.reg` files for the right-click menu.
2. Installer, release workflow, Scoop, and winget.
3. Merge.

Each stage gets its own plan.

## Tests

- Unit tests for the parsers and the graph lanes.
- Tests against real temporary repositories for the commit command. 
  - File states: checked, unchecked, unversioned, deleted, renamed, and staged with another tool.
  - The two cases that need the temporary index.
  - Commits: a failed hook, amend, a merge, and the first commit.
  - Names with spaces, brackets, and Chinese characters.
- A manual checklist for the editor: popups, focus, resize, transparency, and scrolling.

## Left to the builder

- File layout inside each part, the state file format, icon choice, and exact spacing.
- How to draw the graph lines. Slint has a `software-renderer-path` feature that is not tested yet, so test it first.
