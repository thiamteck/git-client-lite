# Message History, Ignore Spaces, and Ignore Files

Date: 2026-12-31. The user approved this design.

## Goal

Three small helpers from IntelliJ for daily work. They have the same names and places as in IntelliJ, where this is possible.

## Message history

- The button "History" beside "Amend" opens a list of the last commit messages, with the newest message first.
- The message that you select replaces the text in the message box.
- The messages come from the reflog of `HEAD`, the local list of Git with all moves of the branch. Only entries of a commit count. An amend counts too.
- The list has the last 25 different messages of the repository, and you can filter it.
- A new clone has no messages. Git removes old entries after about 90 days.

## Ignore spaces

- The button "Ignore Spaces" is in the bar above a diff. The app remembers it.
- If it is on, the diff hides changes of spaces, tabs, and empty lines. Git finds these changes with `-w --ignore-blank-lines`.
- Both sides stay at the same height, also after a hidden empty line.
- You cannot select or revert blocks while it is on, because the diff does not show all changes. An earlier selection of blocks stays.
- A commit does not depend on this button.

## Ignore files

- The menu of an unversioned file or folder has "Add to .gitignore" and "Add to .git/info/exclude". The second file is only on this computer, and Git does not commit it.
- The app adds one line with the exact path to the file in the main folder of the repository. If the file is missing, the app creates it.
- The new line has the same line ends as the file. A backslash protects the special characters of Git.
- The app does not add a line that exists already.
- If a rule in a subfolder cancels the new line, a message tells this to the user.
- Git cannot read a `.gitignore` in UTF-16. The app refuses to change such a file.
- Files that Git tracks do not have these entries, because an ignore rule has no effect on them.

## Approaches

- An own file with messages keeps the messages of failed commits too. But the message box keeps such a text anyway, and the app then has one more file. The user approved the reflog.
- IntelliJ has five choices for spaces. One button covers the daily case.
- A choice of blocks with hidden changes can commit a part that the user did not see. The app does not offer it.
