# Release 0.10.0, drag and drop, and conflicts in submodules: design

Date: 2027-01-02. Status: the owner approved the proposals on 2027-01-02.

Items marked "(call)" are decisions that the author made. The owner did not state them. The earlier designs still apply, mainly the one for [changelists](2027-01-01-changelists-design.md).

## Intent

The app is for daily use, and it works as IntelliJ does. Two gaps are left before the work on commit messages from a coding agent can start. The user moves changes between lists with the mouse, and solves the conflict of a submodule without a terminal.

## Not in this release

- Single lines of one block in different lists. The roadmap had this, because the design of 0.7.0 says that IntelliJ can move lines. That is wrong. The source code of IntelliJ moves each complete block that has a selected line, and our app does the same. The owner left the feature out on 2027-01-02.
- A drag of a block from the diff, of several selected rows, or of a complete list. The tab has no selection of several rows.
- A drag to another window or to another program.
- A merge of the two commits inside the submodule. The user opens the submodule in its own window for this.
- A conflict in which one side deleted the submodule, or has a file in its place. The app names this case and sends the user to a terminal, as today (call).
- Submodules inside the submodule. The app does not switch them (call).

## What must not happen

- A drag moves a file that the user did not drag, for example because a refresh changed the rows in the meantime.
- A short movement during a click moves a file.
- "Accept" loses open changes, or commits that exist only in the submodule.
- "Accept" marks the conflict as solved, but the submodule folder stays at another commit. The next commit can then bring the other version back.

## Approaches

| Feature | Chosen | Not chosen |
|---|---|---|
| Drag | The mouse events of the row. All rows have the same height, so the position gives the target row. | The drag elements of Slint. They are made for drags between windows, and we do not need that. |
| Switch of the submodule | The app runs the checks, then `git checkout --detach` in the submodule, and then writes the index entry. | `git submodule update`. The configuration `submodule.<name>.update` can change it into a merge or nothing, and it can use the network. |

## Drag and drop

- The user presses the left button on a file or a folder in a changelist, and moves the mouse. The drag starts after 6 pixels (call). The press also selects the row, as today.
- The target is a list. Each row in it counts, also its heading. All visible rows of the target list get a highlight. A small label with the name of the file or folder follows the mouse (call).
- On release, the change moves to the target list. The result is the same as with "Move to Another Changelist...": the checks follow the same rule, and a file with blocks in two lists moves only the blocks of its row.
- Without a target, nothing happens. These are not a target: the list from which the change comes, "Conflicts", "Unversioned Files", and the space below the last row.
- Esc cancels the drag.
- Near the top or the bottom edge of the tab, the rows scroll while the user holds the mouse there (call).
- These rows do not start a drag: headings, conflicts, unversioned files and their folders. During an open operation, and while a Git command runs, no row does.
- The app remembers the files at the start of the drag. If a refresh happens in the meantime, it moves only those of them that are still in the same list.

## Conflict in a submodule

The view area shows a text instead of the panes:

```
This is a submodule. Select the commit that it must use.

Yours: cc258f2 Add the login page
Theirs: fa77378 Fix the currency

To merge the two commits, do it in the submodule folder. Then select "Mark as Resolved".
```

If a commit is not on the computer, the line has only its hash and the text "(not on this computer)".

"Accept Yours" and "Accept Theirs" do these steps:

1. If the folder of the submodule is empty, or already at the selected commit, the app only writes the index entry. Open changes in the submodule stay.
2. The app refuses if the submodule has changed or new files. Ignored files do not count.
3. The app refuses if the submodule has an operation that is not complete, such as a merge.
4. The app refuses if the current commit of the submodule, or one before it, is in no branch, no tag, no remote branch, and not in one of the sides of the conflict.
5. The app refuses if the selected commit is not on this computer. The text tells the user to fetch in the submodule.
6. The app switches the submodule to the commit. A branch in the submodule stays where it is.
7. The app writes the index entry, and the conflict is solved.

If step 6 fails, the conflict stays as it is. During a rebase, Git swaps the two sides. The app already knows this for files.

The question "Replace the file on disk?" does not appear for a submodule, because the steps above already protect it. "Mark as Resolved" takes the current commit of the submodule, as today.

## Limits

- No new dependency. The program stays below 15 MB (1 MB is 1,048,576 bytes). It has 14.6 MB now.
- Private memory stays at about 15 MB with a small repository.

## Facts from the tests

I tested these on 2027-01-02 with Git 2.34.1, 2.53.0, and 2.56.1.

- In a conflict, the index has the mode 160000 and one commit for each side. The folder stays at your commit.
- `git checkout --theirs` ends without an error, but the conflict stays.
- `git update-index --cacheinfo` with the mode 160000 solves the conflict, also with an empty folder. The next commit then has the selected commit.
- `git checkout --detach` in the submodule refuses if it would replace an open change.
- In a rebase, stage 2 is the other branch.
- If one side deleted the submodule, the index has no entry for that side.
- Git 2.34 reports a difference to `AUTO_MERGE` for a submodule without an edit, so the app cannot use this check here.

## Left to the builder

- The look of the label and the highlight.
- The speed of the scrolling at the edges.
