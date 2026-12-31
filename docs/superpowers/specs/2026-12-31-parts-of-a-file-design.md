# Release 0.4.0, parts of a file: design

Date: 2026-12-31. Status: approved on 2026-12-31.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) and the later designs still apply. This design replaces their rule against a commit of a part of a file. There is still no staging.

## Intent

The owner does not use these features much. The instruction is: do it as IntelliJ does it. A user of IntelliJ expects to commit some blocks of a file and to leave the others open.

## Goals

- Select single blocks of a file for a commit.
- Revert one block.
- See which words changed in a line.

## Not in this release

- Commit single lines. IntelliJ has "Split Chunks and Include Selected Lines into Commit". It stays on the roadmap.
- Changelists, a stash of single blocks, and an editor in the diff.
- Settings for the highlight of words (call).

## What must not happen

- A commit has a change that the user did not see as checked.
- A revert changes a line outside its block, or its line end.
- A commit changes a file on disk.

## Approaches

1. Git applies only the checked blocks. The app gives Git a patch with these blocks. The owner chose this one.
2. The app builds the new content of the file. Single lines are then easier later, but the app must handle encodings and line ends itself.
3. The app uses the staging area. This is the least code, but it shows staging to the user.

## Blocks in the diff

A block is one change in the output of `git diff -U0`. The view already colors these blocks.

- The right side of the diff has a checkbox and a revert arrow at the first line of each block. A block that only deletes lines has them at the line above the gap, or at the first line of the file.
- A click on the checkbox changes the choice. Space does the same for the block at the caret (call).
- The checkboxes always show, not only under the mouse (call).
- They show only for a modified or renamed text file, in the diff against the last commit.
- They do not show for new, deleted, and conflicted files, for UTF-16 files (call), or in the diff of a commit or a stash.
- During a merge, a cherry-pick, a revert, or a rebase, there are no checkboxes. Git or the app commits complete files there. The revert arrow is also off (call).

## The checkbox of a file

- All blocks checked: the file is checked, and the commit takes the file from disk, as today.
- No block checked: the file is not checked.
- Some blocks checked: the file shows a dash. A folder with such a file also shows a dash.
- A click on a dash checks all blocks. The next click removes all checks.

The app keeps the choice in memory, as it does for files. It is gone after the app closes.

## After an edit of the file

The app knows a block by its removed and added lines, and not by its line number. If two blocks are equal, their order decides.

- A block that did not change keeps its choice.
- If the number of equal blocks changes and one of them was checked, all of them become unchecked (call). The app does not guess.
- In a file with a dash, a new or changed block starts unchecked. In a file with a check, all blocks stay checked.
- If no checked block is left, the file is not checked.

The help of IntelliJ does not describe this case. These rules are a call.

## Commit

- If no file has a dash, the commit works as today.
- If a file has a dash, the app uses the temporary index that it already has for special cases. For such a file, it reads the diff again, keeps the checked blocks, and runs `git apply --cached --unidiff-zero`.
- The app counts the line numbers of the checked blocks again, because Git trusts them.
- If a checked block does not exist anymore, the app does not commit. It names the file and loads the changes again.
- If one of several equal blocks is checked, and their number changed, the app also stops (call). Their order can then point to the wrong block. An edit that only moves the lines does not stop the commit.
- After the commit, the other blocks are still open changes. They start unchecked, because the file had a dash.
- Amend works in the same way.
- If the commit fails, for example because of a hook, the index and all choices stay as they were.

A hook can look at the file on disk, and there it also finds the unchecked blocks. If a hook runs `git add` for the file, the commit has all blocks. The app does not prevent this (call). It is the same with staged blocks in Git.

## Revert of a block

- The arrow asks first, as the revert of a file does: "Revert this block?" The text says that the change gets lost.
- After the answer, the app reads the diff again. If the block is not there with the same lines at the same place, the app stops with a message and changes nothing.
- The app then runs `git apply --reverse --unidiff-zero` for this block. Its line numbers must fit the file on disk, with all other blocks still in it.
- All other lines keep their content and their line ends.
- If the block was the last change, the file disappears from the list. For this, the app also resets the file in the index (call). A renamed file stays in the list as a rename.
- In all other cases, the index does not change.

## Changed words

- In a block with removed and added lines, the app compares the first removed line with the first added line, and so on. A line without a partner has no highlight.
- Changed words get a stronger color than the line. If nothing in two lines is equal, only the line has a color.
- This works in every diff: open changes, commits, and stashes. The merge screen stays as it is.
- Lines with more than 1,000 characters have no highlight (call).

## Facts from the tests

I tested these on 2026-12-31 with Git 2.34.1 and 2.56.1, and the line numbers also with 2.53.0.

- `git apply --cached --unidiff-zero` commits the right blocks with Unix and Windows line ends, with both values of `core.autocrlf`, and in a renamed file.
- If an earlier block is left out, the line numbers from `git diff` are wrong. Git then put a new line two lines too low, with exit code 0. With line numbers that were counted again, all tested blocks were right. The tests need a skipped block that adds lines above the selected block.
- Without context lines, Git does not always refuse a patch that does not fit. If lines moved, it put a deleted line back at the wrong place with exit code 0. So the app must compare the diff first.
- With `core.autocrlf=true`, a revert gave Windows line ends to every line of a file with Unix line ends. The app must prevent this.
- The option `apply.whitespace` of the user can stop or change a patch. The app sets `--whitespace=nowarn`.

## Limits

- The checkboxes show at the same time as the diff. A diff with 10,000 changed lines loads at most 100 ms slower than in 0.3.0.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.

## Left to the builder

- The look of the checkbox and the arrow in the margin of the editor.
- How the words are compared. If the code is small, do not add a dependency.
- How a revert keeps the line ends.
