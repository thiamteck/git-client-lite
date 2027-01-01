# Release 0.6.0, edit in the diff and commit single lines: design

Date: 2027-01-01. Status: approved on 2027-01-01.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [first design](2026-12-24-git-client-lite-design.md) and the later designs still apply. This design replaces two rules of [parts of a file](2026-12-31-parts-of-a-file-design.md): no single lines, and no editor in the diff. There is still no staging.

## Intent

The app is for daily use, and it works as IntelliJ does. Two things still send the user to another program: a small correction in a diff, and a commit of some lines of a block. The pull asks the same question each time. If a command does something unexpected, the user cannot see what Git did.

## Goals

- Edit a changed file in the right side of the diff.
- Commit single lines of a block.
- Remember merge or rebase for a pull.
- Show the Git commands of each action.

## Not in this release

- Changelists.
- An editor for a file without changes, for a new file, or in the "File" view (call). These stay read-only.
- A revert of single lines. The arrow still reverts a complete block (call).
- Settings for the time of the automatic save.
- A console where the user types commands.

## What must not happen

- The app loses text that the user typed.
- The app overwrites a change of another program without a question.
- A save changes the encoding or the line end of a line that the user did not touch.
- A commit has a line that the user did not see as checked.
- The console shows a password.

## Approaches

The owner chose the first approach for each feature on 2027-01-01.

| Feature | Chosen | Not chosen |
|---|---|---|
| Save an edit | Automatic, as in IntelliJ | Ctrl+S. The app must then ask about unsaved text in many places. |
| Single lines | Split a block from the right-click menu, as in IntelliJ | A checkbox on every line. Each diff is then crowded. |
| Merge or rebase | The app remembers the choice | `pull.rebase` in Git. The app then changes the Git settings of the user. |
| Git commands | A Console beside the log, with the commands that change something | All commands. Each refresh runs many commands that only read. |

## First step: two findings of the code review

These two changes do not change what the user sees. They come first, because the features touch the same code.

- Finding 6: the log and the push window share one type for the files of a commit.
- Finding 11: `modal` creates the reply, so each window does not repeat that code.

## Edit in the diff

### Which files

If all of these are true, the right side accepts text:

- The diff compares a file on disk with the last commit, and the file is on both sides.
- The app can turn the text into exactly the same bytes again. `decode_exact` already tells this for the merge screen.
- The file is not a link (call).
- No Git command of an action runs. During a command, the right side is locked.

In all other cases, the right side is read-only, as today. "Ignore Spaces" does not change this. A file with open conflicts still uses the merge screen.

### Save

- The app saves one second after the last change (call).
- It also saves before each of these: another view, a refresh, a commit or another action, another repository, a switch to another program, and the close of the window.
- The bytes of all lines that the user did not touch stay the same. Enter writes the line end that the file uses. This is the same as in the merge screen.
- If the text is the same as on disk, the app writes nothing.

Before each save, the app reads the file again. If the bytes are not the ones that it loaded or saved last, another program changed the file. The app then asks "Replace the file on disk?" with these answers:

- "Replace" writes the text of the user.
- "Load from Disk" discards the text of the user, and loads the file again.
- "Cancel" does nothing. The text stays in the editor.

If the file is gone, or if it has conflicts now, there is no "Replace" (call). The app never writes an edit over conflict markers, and it does not create a deleted file again. The user can copy the text, or discard it.

### If the text cannot be saved

A save can fail, for example because of a locked file or a character that the encoding does not have. The same rules apply after "Cancel" (all are calls):

- The text stays in the editor, and the title shows "Not saved".
- The automatic save does not show the same question or error again after each key. It tries again without a message. If that works, "Not saved" disappears.
- A refresh updates the lists, but it does not touch the editor.
- An action, another view, another repository, and the close of the window need the save. If it fails again, the app shows the reason with the answers "Discard My Edit" and "Cancel". With "Cancel", the app stays where it is. So the user can always leave, and no text gets lost without a question.

### After a save

- The app reads the diff again and updates colors, gaps, and checkboxes. The text, the caret, the scroll position, and Undo stay. The merge screen already does this.
- If the user types during that time, the app ignores the old result. The next save brings a new one.
- The checks follow the rules for an edit in [parts of a file](2026-12-31-parts-of-a-file-design.md). In a file with a dash, a new block starts unchecked. In a checked file, all blocks stay checked.
- If the user edits a checked block in the app, it stays checked (decision of the user, 2027-01-01). The app compares the committed lines of the blocks, because an edit does not move them. If a checked and an unchecked block become one block, that block is not checked.
- If the last difference is gone, the file leaves the list. The editor stays open until the user opens another view (call). Undo then brings the change back.
- The app remembers the checks and splits of the file in the editor until the user opens another view (call). If the file comes back into the list, an earlier unchecked block is still unchecked.
- The diff keeps its committed file while the view is open (call). Many edits in a renamed file can make Git show a deletion and a new file. The list then shows that, but the editor does not change.

Ctrl+Z and Ctrl+Y work until the user opens another view, or until the app loads the text from disk again. That happens after a revert, a pull, a change of another program, and "Load from Disk". With the old Undo steps, Ctrl+Z can write old text over the work of another program. The revert arrow still asks first, because Ctrl+Z does not take it back.

### A commit directly after an edit

The save before a commit can change the blocks of a file with a dash. The commit then does not start (call). The app updates the checkboxes and tells the user to look at them again. In a file where everything is checked, the commit starts, because it takes the complete file.

### A gap above the first line

If a diff starts with deleted lines above line 1, both sides show an extra empty line today. In an editor, this line can get into the file. So a diff with an editable side shows this gap below line 1, as the merge screen does (call). The checkbox of such a block is then at line 1. Read-only diffs keep their look.

### Keys and menu

- If the right side accepts text, Space now writes a space there. On the left side, it still changes the checkbox. Ctrl+Space changes the checkbox of the block at the caret on both sides (call).
- The right-click menu of the editor has Undo, Redo, Cut, Copy, Paste, and Select All. Entries that do not work on a read-only side are off. Today, the editor shows its own menu with the same entries.

## Commit single lines

### Split a block

- The right-click menu has the entry "Split Chunks and Include Selected Lines into Commit". It is there where checkboxes are possible today.
- It works on the selected lines, or on the line at the mouse without a selection. It works on both sides.
- Each block with a selected line is split into its rows. A row is what the diff shows at one height: an old line, a new line, or both.
- The selected rows become checked. The other rows of these blocks become unchecked. Blocks without a selected line keep their check (call).
- If one of these blocks is already split, the selected rows become checked, and the other rows keep their check (call).
- Each row then has its own checkbox. A row with a new line has it on the right side. A row with only an old line has it on the left side, because the right side has a gap there.
- A click on the checkbox changes only this row. Ctrl+Space does the same for the row at the caret.
- The revert arrow stays at the first line of the block.
- A block with only one row is not split. The entry then only checks it.

An old line and the new line beside it belong together. The commit has both or none of them (call). With separate checks, a commit can have the old and the new version of one line.

### Blocks that cannot split

If a block has a line without a line end, the entry does not split it, and the app says why (call). See "Facts from the tests".

### Join again

The menu has the entry "Join Lines" for a split block (call). All its rows become one block again. If all rows were checked, the block is checked. If not, it is not checked. If the user clicks the dash of the file, all rows become checked, and the split stays.

### After a change of the file

- The app knows a split block by its lines, as it knows each block. If the block did not change, it stays split, with the same checks.
- If one of its lines changed, the split is gone. If the user made the change in the app and all rows were checked, the new block is checked. If not, it is not checked.
- If equal blocks exist and their number changes, the rules for equal blocks apply. All of them lose the split.
- The app keeps splits in memory, as it does with the checks.

### Commit

A row is a small block with its own line numbers. The commit works as with blocks: the app reads the diff again, splits the same blocks, and gives Git a patch of the checked rows. If a checked row does not exist anymore, the app does not commit, and it names the file.

After the commit, the other rows are still open changes. They form normal blocks, and they start unchecked.

## Merge or rebase for a pull

- The question "Merge or rebase?" gets the checkbox "Do not ask again". It is off at first. It counts for the button that the user then presses. With "Cancel", the app remembers nothing.
- After that, a pull with new commits on both sides does the remembered action without this question. A refused push does the same, and then pushes again.
- The app still shows its other warnings, for example before a rebase of commits that are on a remote.
- A right-click on "Pull" shows a menu with "Ask Each Time", "Merge", and "Rebase". The current choice has a mark.
- The choice applies to all repositories, and it stays after a restart (call). IntelliJ stores it for each project, but this app has no settings for a repository.
- The app does not read or write `pull.rebase`.

## Console

- The area at the bottom gets two tabs: "Log" and "Console". The filters show only with the log. "Hide Log" hides both tabs, and its text becomes "Hide" and "Show" (call).
- The console lists each action of the user that changes something, such as a commit, a pull, or a stash. The newest action is at the bottom.
- An action has its time, its name, and its result. Below it are all Git commands that it ran, in their order, with the output of each command. An action that failed has the error color.
- The list shows the commands during the action, and not only at its end.
- The owner also chose "each command that failed". This design shows a failed command only inside an action (call). Outside of an action, some commands fail as expected. An example is the test for a branch without commits. Real errors of these commands already show in the app.
- A command appears with the arguments that Git gets, but without the fixed settings that the app adds to each command (call).
- Some commands read file names from their input. The console shows up to 10 of these names below the command, and the number of the others. For a patch, it shows only "(patch)" (call).
- A refused push gives several entries, such as Push, Fetch, Rebase, and Push, because these are separate actions (call).
- The app hides passwords in addresses, in the command and in its output.
- The text is read-only, and the user can select and copy it. The menu has "Clear".
- The app keeps the last 200 actions, and at most 20,000 characters for the output of one command (call). It writes nothing to disk, so the console is empty after a restart.
- After a change of the repository, the list stays. An action from another repository also shows the name of that repository (call).

## Facts from the tests

I tested these on 2027-01-01 with Git 2.34.1, 2.53.0, and 2.56.1. All three gave the same results.

- A patch where each row is its own block commits the right rows: one changed row in the middle, two rows with a skipped row between them, and a row with only a deleted line.
- Git does not refuse a new line below a last line that has no line end. It wrote `lastmore` as one line, with exit code 0. So a block with such a line cannot split.
- All commands of an action already go through one function in the app. The editor already sets the line end of the file for Enter.

## Limits

- The user does not notice the save and the update of the diff while typing, in a file with 10,000 lines.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.

## Order of the work

1. The two findings of the code review.
2. Merge or rebase for a pull, and the console.
3. Edit in the diff.
4. Commit single lines.

Each step has its own tests. After step 4, a fresh reviewer looks at the complete branch, mainly at the save and at the patch of rows.

## Left to the builder

- The look of the console and of the marks in the menu.
- How the left side shows checkboxes for rows with only an old line.
- How the app locks the editor during an action.
