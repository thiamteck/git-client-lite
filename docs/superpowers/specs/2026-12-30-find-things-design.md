# Release 0.3.0, find things: design

Date: 2026-12-30. Status: approved and built on 2026-12-30.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) still applies.

## Intent

The owner wants to answer three questions without IntelliJ or a terminal:

- Where is that commit?
- What happened to this file?
- Who changed this line?

## Goals

- Search the log by text or hash, and filter it by author, path, and date.
- Show the history of one file, also across renames.
- Show the date and the author of each line in the file view.
- Tell the user that a merge had nothing to do.

## Non-goals

- Saved searches, regular expressions, and an exact date range.
- A search in the content of the changes, such as `git log -S`.
- Several file histories at the same time.
- Annotate in the diff and in the merge screen.
- History of selected lines.
- Actions on a commit. They come in 0.4.0.

## Anti-goals

- Nothing in this release changes the repository.
- A search never blocks the window.

## Approaches

| Approach | Trade-off | Result |
|---|---|---|
| A. Filters and file history in the existing log | One list with one behavior. The user sees the log or one file history, not both | Chosen by the owner |
| B. A tab for each file history, as in IntelliJ | Several histories at once, but tabs need their own state | Not chosen |
| C. A separate search window | The main window stays the same, but the user works in two windows | Not chosen |

## Facts from the tests

Git 2.53 and Git 2.34.1 gave the same results in the tests of behavior. The times are from Git 2.53.

- In a generated history of 60,000 commits, a filter by text, author, or date took 0.4 to 0.7 seconds. A file history took about 2 seconds, and Annotate took about 1 second.
- `git log --follow` with `--skip` returned no commits after a rename. The app cannot load a file history page by page.
- `git log --follow` with `--grep` lost all commits before a rename. The app cannot combine them.
- `--follow --name-status` gives the name of the file in each commit. Without `-c`, it leaves out all merges.
- `git blame` of the file on disk marks uncommitted lines with a hash of zeros. It works after a staged rename, and fails for an unversioned file.
- A merge with nothing to do ends without an error, and `HEAD` stays the same.

## Log filters

The filters are in the row of the "Hide Log" button. A closed log hides them.

```
Hide Log  [Search text or hash    ] [Author   ] [Path      ] [Any date v]  Clear
```

- The filters work together: a commit must match all of them. They also apply to the branch that is selected on the left.
- The search starts 300 ms after the last key. Enter starts it immediately. (call)
- Upper and lower case are equal. All characters are literal, so `[login]` finds `[login]`.
- Text: Git searches the whole message for the complete text. It is one phrase, not a list of words. (call)
- Hash: if the text is 7 to 40 hexadecimal digits and names a commit, the log shows only this commit. The other filters and the branch do not matter then. Shorter texts are normal text, because in a large repository almost each group of four digits is the start of some hash. (call)
- Author: a part of the name or of the email address.
- Path: a part of a path, such as `app.rs` or `src/app`. A backslash counts as a slash.
- Date: a menu with "Any date", "Last 7 days", "Last 30 days", and "Last 365 days". Git compares the commit date. After a rebase, it can differ from the author date in the list. (call)
- "Clear" is visible only with an active filter. Escape in a field empties this field.
- Without a match, the list shows "No commits match."
- With an active filter, the graph is hidden, because the commits in between are missing.
- The filters stay after a refresh and after a click on another branch. A new repository clears them. The app does not save them. (call)
- The log still loads 5,000 commits at a time.

### Git commands

| Filter | Options |
|---|---|
| Text | `--regexp-ignore-case --fixed-strings --grep=<text>` |
| Author | `--regexp-ignore-case --fixed-strings --author=<text>` |
| Date | `--since=<n>.days` |
| Path | `--name-only`, and the app compares the names |
| Hash | `git rev-parse --verify --quiet <text>^{commit}`, and then `git log -n1 <hash>` |

- A branch name can also look like a hash. If the resulting hash does not start with the text, the app ignores it.
- A path pattern of Git needs 5 seconds for 60,000 commits. So 8 processes list the names at the same time, and each reads a part of the history.

## File history

- "Show History" is in the right-click menu of a file. The menu is in the Commit tab, in the Files tab, and in the changed files of a commit. The Files tab gets this menu for the first time.
- In the Commit tab and the Files tab, the history starts at `HEAD`. In the changed files of a commit, it starts at this commit. So the user can also see the history of a file that was deleted later. (call)
- For an uncommitted rename, the history uses the old name. An added or unversioned file has no commit yet, so both entries are off.
- If the log is closed, the app opens it. In place of the filters, the row shows a label with a button that closes it:

```
Hide Log  History of src/app.rs  [x]
```

- The list has no graph. A click on a commit shows its details on the right as before. It also shows the diff of this file in the view area, with the name that the file had then. (call)
- The label button returns to the log with its earlier filters. A click on a branch does the same. (call)
- The app loads the complete history in one step. If a branch, a tag, or `HEAD` moved, a refresh loads it again.
- Command: `git log --topo-order --follow -c --combined-all-paths --name-status -z <start> -- <path>`. If the file is different from the file in both parents, the list has the merge. Two examples are a solved conflict and a change on both branches.
- If another branch renamed the file, Git can leave out changes that happened to the old name before the merge.

## Annotate

- A button "Annotate" is next to "Diff" and "File". It is visible only in the file view, and it turns the annotations on and off.
- "Annotate" is also in the three right-click menus. It opens the file view with annotations.
- The annotations are in a margin between the line numbers and the code. The editor already has this margin for the merge buttons. The author name is cut after 20 characters. (call)

```
14  2026-11-02 Bob  | fn total() {
15  2026-12-20 Ann  |     sum + shipping
16  Not committed   |     + tax
```

- A click on an annotation shows the details of this commit in the log panel. If the log is closed, the app opens it. If the commit is in the list, the app selects it and scrolls to it. The filters do not change. (call)
- Lines that are not committed have no action.
- The state stays on for the next file until the user turns it off. The app does not save it. (call)
- The file appears first, and the annotations appear after Git returns them.
- For a file on disk, the command is `git blame --porcelain --no-textconv -- <path>`. For a file at a commit, it is `git blame --porcelain --no-textconv <hash> -- <path>`.
- If the number of lines does not match the view, the app shows no annotations. A write by another program at the same moment can cause this, and also a file with the line ends of an old Mac. After a click on Annotate, a message tells the reason. (call)
- A refresh loads the annotations again, also for the same text, because a commit changes them.
- An unversioned, conflicted, or deleted file, a submodule, and a binary file have no annotations. The button and the menu entry are off, or the error text of Git appears.

## Merge with nothing to do

If `HEAD` already contains the selected branch, the app does not start the merge. It shows this message:

```
Nothing to merge
main already contains all commits of feature/discount.
```

## Structure

| Part | Change |
|---|---|
| `log` | A filter for `load`, and a function for the history of a file |
| `blame` (new) | Turns the output of `git blame` into one entry for each line |
| `editor` | Annotations in the margin of the merge buttons, with the same event for a click |
| `app/log_panel` | The state of the filters and of the file history |
| `app/view` | Loads the annotations |
| `branches` | `is_merged` compares the current branch with another branch |
| `ui` | The filter row, the label of the history, the button, and the menu in the Files tab |

The app has no new dependency.

## Tests

- Tests with real repositories for each filter, all filters together, special characters, and a hash that is also a branch name.
- Tests for a file history with two renames, a deleted file, a start at an old commit, and a file on another branch.
- Tests for annotations with uncommitted lines, a staged rename, UTF-16, an empty file, and a file without a last line end.
- Tests for a merge that has nothing to do, a fast-forward merge, and a real merge.
- Window tests on an invisible desktop for typing, Clear, Escape, the history label, a click on an annotation, and a refresh during a search.
- The suite runs with the current Git and with Git 2.34.1.

## Limits

- The program is at most 20 MB. With a normal repository open, private memory is at most 60 MB.
- In a history of 60,000 commits, the result of a filter appears in at most 2 seconds after the last key.
