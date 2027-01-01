# Release 0.8.0, history of lines, patch files, protected branches, and a light theme: design

Date: 2027-01-01. Status: the owner approved the short version on 2027-01-01. This document adds the details.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) and the later designs still apply.

## Intent

The app is for daily use, and it works as IntelliJ does. Four gaps to IntelliJ are left that a user can meet each week. Who changed these lines, and why? How do I send a change without a push? Why does the app protect only `main` and `master`? Can the window be light?

## Goals

- Show the commits that changed the selected lines.
- Write changes to a patch file, and apply a patch file.
- Let the user say which branches do not allow a force push.
- Offer a light theme, and a theme that follows Windows.

A patch is a text that describes changes. Git can apply it to another copy of the files.

## Not in this release

- A separate window for the history of lines. IntelliJ has one. This app uses the log panel.
- A preview of a patch, other paths for its files, and a partial apply.
- A patch of several commits, or of one file in a commit (call).
- Regular expressions for protected branches. IntelliJ has them.
- A choice of single colors, fonts, or sizes.
- Any other entry in the "Settings" window.

## What must not happen

- A patch changes some files, and then fails at another file.
- "Create Patch..." changes the files, or what Git has as staged.
- A patch misses a change that the user selected, and the app does not say so.
- A branch loses its protection because the app cannot read its stored file.
- The history shows the commits of other lines than the selected ones.
- A text is not readable in the light theme.

## Approaches

| Feature | Chosen | Not chosen |
|---|---|---|
| History of lines | The log panel, with `git log -L` | A separate window, as in IntelliJ. It needs a second list and a second diff. |
| Patch files | Git makes and applies the complete patch | An own reader for patches, with a preview. It is much more code, and its errors can damage files. |
| Protected branches | One text field, for one repository | A switch in the menu of each branch. It cannot protect `release/*`. |
| Theme | Two sets of colors, and a change without a restart | A restart after the change. It is easier, but the user can lose the place in a file. |

## Settings

The repository menu at the top left gets the entry "Settings...". It opens this window:

```
┌ Settings ────────────────────────────────┐
│ Theme               [ Dark            ▾] │
│                                          │
│ Protected branches for git-client-lite   │
│ [ main;master                          ] │
│ A force push cannot replace these.       │
│ Use ; between names, and * for any text. │
│                                          │
│                        [ Cancel ] [ OK ] │
└──────────────────────────────────────────┘
```

- Nothing changes before "OK".
- Without an open repository, the field for the branches is off (call).

## Protected branches

- A `;` separates the names. Spaces around a name do not count. `*` stands for any text, also with a slash. Upper and lower case make no difference, as today.
- Without a change by the user, the list is `main;master`. An empty field protects no branch (call).
- The list applies to this repository, on all remotes.
- The app uses the list at each place that has the fixed names today. These are the force push, and "Edit", "Squash", and "Drop" for commits that a protected remote branch already has.
- The list is in `git-client-lite.txt`, in the `.git` folder. If the app cannot read this file, it stops the action and shows the error.
- The stars of `main` and `master` do not depend on this list (call).

## Light theme

- The choices are "Dark", "Light", and "Sync with Windows". "Dark" is the default, so nothing changes after an update.
- The theme applies to all repositories. The app stores it in its file in `%APPDATA%`. If a second window of the app is open, it gets the theme at its next start (call).
- It changes the main window, all small windows and menus, the editor with its syntax colors, the scroll bars, and the title bars.
- The change is visible immediately. The editor keeps its text, the caret, the selection, the scroll position, and Undo.
- With "Sync with Windows", the app uses the Windows choice for apps. It follows a change while it is open.
- In the dark theme, the title bar is always dark (call). Today, it follows Windows.
- The colors of the light theme come close to "Light" in IntelliJ (call). Each text has a contrast of at least 4.5 to 1 against its background. This also applies to code on the background of a changed line. Line numbers are an exception, as in the dark theme.
- The dialogs of Windows, such as "Open", follow Windows.

## History of selected lines

- The right-click menu of the editor gets "Show History for Selection". It works in a file, in a diff, and in the view of an old commit. Without a selection, it uses the current line.
- The log panel opens with the title "History of Order.java:14-18 at 3f2a9c1d". The line numbers belong to this commit, so a later commit does not change the list (call).
- The list has the commits that changed these lines, the newest first. Git follows the lines through edits above them, and through renames.
- A click on a commit opens its diff of the file, at these lines.
- "Show History" for the complete file stays as it is.

### Lines that are not committed

Git knows only committed lines. If the file has changes, the app first finds the committed lines for the selection:

- A line without a change has one committed line.
- A changed line stands for all committed lines of its block.
- A new line has no committed line.

The app uses the range from the first to the last line that it found. If it finds none, it shows "These lines are not committed yet." and the log does not change (call).

On the left side of a diff, the lines are already committed. In the diff of a commit, the left side starts at the parent of the commit.

The entry is not in the view of a conflict. It is off for a new file. If Git and the editor count the line ends of a file in a different way, the app says so (call).

## Patch files

### Create

| Place | Content of the patch |
|---|---|
| Repository menu, "Create Patch from Checked Changes..." | Everything that a commit would take now |
| Menu of a file in the "Commit" tab, "Create Patch..." | The complete row. For a file in two lists, this is the part of this list. |
| Menu of a folder or a changelist in the "Commit" tab, "Create Patch..." | All rows in it |
| Menu of one commit in the log, "Create Patch..." | The change of the commit, with its author and message |

- Each place also has "Copy as Patch to Clipboard" next to it.
- The checkboxes count only for the first place (call).
- The app asks where to save the file. It suggests a name from the file, the folder, the list, or the message of the commit, such as `Login fix.patch`.
- The patch can have new, deleted, renamed, and binary files.
- Git does not need to stage anything. The staged state and the files stay as they are.
- The patch of a commit has the name and the email address of its author. `git am` can make the same commit from it.
- For a commit, the entry is off if it is a merge. For changes, it is off for a conflict, during an open operation, and in a repository without a commit (call).
- The clipboard takes only text. If a changed line is not valid UTF-8, the app says so and names "Create Patch..." (call).

### Apply

- The repository menu has "Apply Patch..." and "Apply Patch from Clipboard".
- The app saves an open edit first. Then Git applies the complete patch to the files. It does not make a commit.
- If one part does not fit, Git refuses all of it, and no file changes. The app shows the text of Git with the names of the files.
- The changes go to the active changelist. This includes new files, because the app tells Git to watch them. They are then not in "Unversioned Files" (call).
- Git refuses a path outside the repository.
- Some programs change all line ends when they copy a text. If the first line of the patch ends with a Windows line end, the app changes all line ends back (call).
- If the clipboard has no text, the app says "The clipboard has no patch."

## Limits

- The history of three lines in a file with 50 commits, in a repository with 60,000 commits, takes at most 2 seconds.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.
- Git 2.34 or newer, and no new dependency. The app needs more parts of `windows-sys`, which it already has.

## Stored data

`git-client-lite.txt` gets the list of protected branches, and only after the user changed it. The file in `%APPDATA%` gets the theme. [PRIVACY.md](../../../PRIVACY.md) names both. Its address stays, because the winget request uses it.

## Facts from the tests

I tested these on 2027-01-01 with Git 2.34.1 and 2.56.1, and some also with 2.53.0.

- `git log -L` follows lines through a rename. In the repository with 60,000 commits, it took 0.5 seconds for a file with 50 commits. It lists a merge without a diff, so the app must take the file name from the next newer commit.
- A line number after the end of the file is an error.
- `git apply` refuses a complete patch if one file does not fit. It works with Windows line ends in the files. It refuses `../evil.txt`.
- `git apply -N` in 2.34.1 damaged the list of staged files. So the app must not use it. `git add --intent-to-add` after the apply works, also for a renamed file.
- `git show --format=email` ignores settings of the user that change a log. `git apply` and `git am` accept its output, also with a rename.
- A patch with Windows line ends in all lines fails.
- In Slint, each window has its own copy of the theme. A small test program changed the colors of one window while it was open, and the second window did not change. So the app must set the theme in each window.
- The window library can set the color of a title bar while the window is open. I read this in its source, and did not test it.

## Order of the work

1. The settings window with the protected branches.
2. The light theme. It has the largest risk, because it touches each window.
3. The history of selected lines.
4. Patch files.

The app is usable after each step. If a step shows a problem, the earlier steps can still become a release.

## Left to the builder

- The exact colors of the light theme.
- The split of the code into files.
