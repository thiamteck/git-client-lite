# Release 0.7.0, changelists, author, and favorite branches: design

Date: 2027-01-01. Status: approved on 2027-01-01.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) and the later designs still apply. This design changes one rule of the first design: the group "Changes" is now one of several lists.

## Intent

The app is for daily use, and it works as IntelliJ does. A user often works on two things at the same time. Today, the user must clear the correct checkboxes again before each commit. Changelists keep the two things apart. The other two features are small gaps to IntelliJ.

## Goals

- Put changed files and single blocks into named lists, and commit them separately.
- Set another author for one commit, and add a sign-off line.
- Mark branches as favorites, so that they come first.

## Not in this release

- Single lines in different lists. A split block stays in one list, and its lines keep their own checkboxes (call). IntelliJ can move lines.
- A comment for each list. IntelliJ has one (call).
- Drag and drop between lists. The menu does the same (call).
- Unversioned files in lists. They stay in "Unversioned Files" (call).
- Task tracking, and a stash of one list.

## What must not happen

- A commit has a block that the user did not see as checked.
- A block moves to another list, and the app does not show this.
- "Revert..." on a file in one list takes back a block of another list.
- A damaged or missing file of the app stops the start, or hides a change.
- The user forgets that another author is set.

## Approaches

The owner selected single blocks in lists on 2027-01-01, and did not object to the other proposals.

| Feature | Chosen | Not chosen |
|---|---|---|
| Changelists | Files and single blocks, as in IntelliJ | Only complete files. Two changes in one file then stay together. |
| Author and sign-off | A gear button beside "Amend" | Two fields above the message. They take space each day. |
| Favorites | A star in the branch menu | None. This is how IntelliJ does it. |
| Storage | One file in the `.git` folder of the repository | The file of the app in `%APPDATA%`. It keeps entries of deleted repositories. |

## Changelists

### The list

```
▾ ☑ Login fix (active)    2
     ☑ Login.java         2 of 3 blocks
     ☑ login.css
▾ ☐ Changes               2
     ☐ Login.java         1 of 3 blocks
     ☐ notes.txt
▸ ☐ Unversioned Files     3
```

- Without another list, the tab looks as it does today. The group "Changes" is the default list.
- The order is: "Conflicts", the active list, the other lists by name, "Unversioned Files" (call).
- One list is active. New changes go into it. If there is more than one list, its name has the text "(active)" (call).
- An empty list is visible with the number 0, so that the user can activate or delete it (call). If no other list exists, an empty "Changes" is not visible.
- A file with blocks in two lists has a row in each of them. Each row tells how many blocks it has (call).
- The folder tree works inside each list.

### Menus

The right-click menu of a list has these entries:

- "New Changelist..."
- "Set Active Changelist"
- "Rename Changelist..."
- "Delete Changelist". Its changes go to the default list. If the list has changes, the app asks first (call).

"Changes" can have another name, but the user cannot delete it (call).

The menu of a changed file, and of a folder in a list, also has "Move to Another Changelist...". A menu with all other lists opens, with "New Changelist..." at the top. In the diff, the right-click menu has the same entry. It works on the block at the mouse, or on all blocks with a selected line.

Two lists cannot have the same name. Upper and lower case make no difference (call).

### Checkboxes

- A new change in the active list is checked. A new change in another list is not checked. The existing exceptions for deleted files still apply.
- If the user makes another list active, its files become checked, and all other files become unchecked (call). So "activate, then commit" is enough.
- If the user moves a change into the active list, it becomes checked. In another list, it becomes unchecked (call).
- The user can still check changes in several lists. The commit takes everything that is checked, and nothing else.

### The diff

- A click on a row opens the diff of the complete file.
- Only the blocks of the selected row have checkboxes. The blocks of other lists have gray colors, no checkbox, and no revert arrow (call).
- The user can edit all blocks.
- If the file is in more than one list, the title shows the name of the list.

### Which files can be in two lists

These are the files with checkboxes for blocks today. A new, deleted, or binary file is always complete in one list. If a file loses its blocks, for example because another program deletes it, it goes completely to the active list and is not checked (call).

### How the app finds a block again

The app remembers four things about each block of a file in two lists: its committed lines, its lines on the disk, a hash of its text, and its list. It also remembers the version of the committed file. After each change, it uses the first rule that fits:

1. The text is equal, and the block is at the same committed line or at the same line on the disk.
2. The text is equal, and the number of blocks with this text did not change. The order then tells which one it is.
3. The committed file is the same, and the block takes the place of earlier blocks. If all of them were in one list, the block stays in that list.
4. In all other cases, the block is new.

Rule 3 also applies to a change in another editor, because most edits happen there. This is only for the list. The rules for the checkbox stay as they are: in a file with a dash, a change by another program clears the check.

If blocks of two lists become one block, it goes to the active list and is not checked (call). The view then shows a message with the name of that list one time.

In a file that is completely in one list, all blocks belong to that list, also new ones (call). In a file in two lists, a new block goes to the active list.

### After a commit

- Changes that are not in the commit stay in their lists.
- If the commit empties a list, the app deletes it, except if the list is active or the default (call). If an empty list stops being active, the app deletes it too.
- A list that is empty for another reason, such as a switch of the branch, stays.

If a file has no change anymore, the app forgets its list. If the change comes back later, for example from a stash, it goes to the active list (call). One exception exists today and stays: the file in the editor keeps its state until another view opens.

### Revert

"Revert..." on a file in two lists takes back only the blocks of that row. The question says so. Each block uses the checks of the revert arrow. If one of them fails, the app stops and names the file.

### During a merge, a rebase, a cherry-pick, or a revert

Git decides then which files the commit contains. The tab shows the groups of today, without lists. The app keeps the lists and does not change them. After the operation, each change that is still there returns to its list (call).

### The commit

The commit works as today. A file with unchecked blocks, or with blocks in another list, uses the temporary index. If a block of the commit is not there anymore, the app does not commit, and it names the file.

## Author and sign-off

- A gear button beside "Amend" opens a small window with the title "Commit Options". It has the field "Author" and the checkbox "Sign-off commit".
- The field accepts "Name <email>". An arrow shows the authors of the last 1,000 commits, without duplicates (call). An empty field means the user of Git.
- The app accepts only this form (call). Git also accepts a part of a name and then searches the log. That can select the wrong person.
- The author applies to the next commit only. While it is set, the text "Author: Sam Reader" with an "x" is above the buttons. After a successful commit, it is gone.
- With "Amend", an empty field keeps the author of the commit. A value replaces it.
- During an open operation, the field is off. A cherry-pick then keeps its first author.
- "Sign-off commit" stays on for this repository until the user turns it off. It adds the line "Signed-off-by: Name <email>" at the end of the message, with the user of Git. It also applies to a merge, a cherry-pick, and a revert that the app commits.
- While the sign-off is on, the gear has the color of a selected button (call).

## Favorite branches

- The branch menu shows a star before each branch. A click on the star changes it, and the menu stays open. If the filter does not have the keyboard, Space does the same for the selected branch.
- In the log, the right-click menu of a branch has "Mark as Favorite" or "Remove from Favorites". A favorite has a star there too.
- Favorites come first in their group: "Local", and each remote. The order is otherwise as today.
- `main` and `master` are favorites from the start, also on a remote. The user can remove the star.
- A star belongs to the full name of the branch. If the app renames a branch, the star moves with it. If a branch is gone, its star is gone after the next refresh of the branches (call).
- The menus for merge and rebase show the same order and the same stars.

## The stored file

- The name is `git-client-lite.txt`, in the `.git` folder of the repository. Each worktree has its own file, because its changes are different too. The stars are then also separate (call).
- It has names of lists, paths of files, line numbers, hashes, stars, and the sign-off choice. It has no content of files.
- If the user does not use these features, the app does not write it.
- The app writes a new file first and then renames it, so a crash leaves no half file.
- Two windows can show the same repository. Each refresh reads the file again. If both change it at the same time, the last one wins.
- If a line is damaged, the app ignores that line. If a file has no list, it goes to the default list. So each change is always visible.
- The checkboxes are not stored, as today. After the start, the active list is checked.

[PRIVACY.md](../../../PRIVACY.md) says that the app stores one file. It gets a new sentence about this second file, and the push of the release brings that change. The address stays, because the winget request uses it.

## Limits

- A refresh with 1,000 changed files in five lists takes at most 50 ms longer than in 0.6.0.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.

## Facts from the tests

I tested these on 2027-01-01 with Git 2.53.0.

- A file had two equal new blocks. Then I committed the first one. The second block kept its line on the disk (22), but its committed line changed from 20 to 21. An edit does the opposite. So rule 1 needs both numbers.
- `git commit --only` accepts `--author` and `--signoff` together. An amend keeps the author and does not add the same sign-off line twice.
- `--author=Sam` selected "Sam Reader" from the log without a question. This is why the app needs the complete form.
- `--signoff` works for the commit of a merge, a cherry-pick, and a revert with conflicts. The cherry-pick kept its first author.
- A worktree has its own folder for the stored file.

## Order of the work

1. Author and sign-off, and the stored file.
2. Favorite branches.
3. Lists with complete files.
4. Blocks in lists: first the rules to find a block again, with a random test, and then the commit, the diff, and the revert.

The app is usable after each step. If step 4 shows a problem, steps 1 to 3 can still become a release.

## Left to the builder

- The look of the star, the gear, and the gray blocks.
- The format of the stored file.
- The split of the code into files.
