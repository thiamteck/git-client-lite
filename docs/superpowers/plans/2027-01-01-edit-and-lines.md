# Edit in the diff, single lines, and the console: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user edits a changed file in the diff and commits single lines. The app remembers merge or rebase, and shows the Git commands of each action.

**Architecture:** All rules for files and patches are in `edit.rs`, `part.rs`, and `console.rs`, without a window. The suite tests them with real Git. The app adds only states and events. A row of a split block is a small `Block`, so the existing patch code commits it. The right pane of a diff is already the pane that the merge screen edits (`RESULT`).

**Tech stack:** Rust 1.100.1, Slint 1.19.1, Scintilla 5.6.7, the installed Git.

**Spec:** `docs/superpowers/specs/2027-01-01-edit-and-lines-design.md`

## Global constraints

- Git 2.34 or newer. No new dependency.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.
- The bytes of all lines that the user did not touch stay the same.
- The app never writes an edit over conflict markers, and it never creates a deleted file again.
- No password in the console.
- All texts follow the simple-english rules.
- Build and test: `export CARGO_TARGET_DIR="$USERPROFILE/.cargo-target/git-client-lite"`, then `mise exec -- cargo test -j 4`. Each task ends with `cargo clippy --all-targets --locked -- -D warnings` and `cargo fmt --check`.
- Window tests run only through `tests/window/run.ps1`, at most three at a time.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed.

## Review focus

1. The user types while a save or a diff runs. No typed character gets lost, and an old diff never marks a newer text. Task 7.
2. Another program changes, deletes, or gives conflicts to the file while an edit is open. The app asks and does not write. Tasks 5 and 7.
3. A file with mixed line ends, a byte order mark, UTF-16, or GBK. Untouched lines keep their bytes. Task 5.
4. A commit directly after an edit of a partly checked file. The commit stops, and nothing is committed without a check that the user saw. Task 8.
5. A split block with more old than new lines, with two equal rows, or with a skipped row above a selected one. The commit has exactly the checked rows. Task 9.

---

### Task 1: The two findings of the code review

**Files:** modify `src/app.rs`, `src/app/history.rs`, `src/app/repositories.rs`, `src/app/sync.rs`, `src/app/log_panel.rs`.

**Interfaces, produces:**

```rust
// app.rs. `modal` creates the reply, closes the window, and gives the reply to `connect`.
async fn modal<W: ComponentHandle, T: Default + Send + 'static>(&self, window: &W, size: (f32, f32), low: bool,
    start: impl Fn(&W), connect: impl FnOnce(&W, Reply<T>)) -> T;

// log_panel.rs. The log and the push window both use it.
#[derive(Default)]
pub struct CommitFiles { pub commit: Option<(String, Details)>, pub rows: Vec<Row>, closed: HashSet<String> }
impl CommitFiles {
    pub fn show(&mut self, tree: bool) -> Vec<FileRow>;
    pub fn fold(&mut self, row: usize, open: bool) -> bool;   // false if the row is no folder
    pub fn view(&self, row: usize) -> Option<View>;            // none for a folder
}
```

- [ ] Write the unit test `folds_and_finds_the_files_of_a_commit` in `log_panel.rs`. Changes `src/a.rs` and `b.rs` as a tree: `fold(0, false)` is true and hides `a.rs`. `fold` of a file is false. `view` of the folder is `None`. `view` of `b.rs` has the hash and the path.
- [ ] Run it. Expected: it does not compile, because `CommitFiles` is missing.
- [ ] Add `CommitFiles`. Use it in `LogPanel` (instead of `details`, `files`, `closed`) and in `push_window` (instead of `Selected`). Comparisons in the log keep their rules.
- [ ] Change `modal` and its nine callers. No text, size, or key changes.
- [ ] Run the suite and the window tests `push`, `edit-history`, `repositories`, `refs`, `file-history`, `old-commit`. Expected: all pass.
- [ ] Commit: `refactor: share the files of a commit, and create the reply of a window in one place`.

### Task 2: Remember merge or rebase

**Files:** modify `src/state.rs`, `src/app/sync.rs`, `src/app/branch_menu.rs`, `src/app.rs`, `ui/dialog.slint`, `ui/main.slint`, `ui/theme.slint` . Test: `tests/suite/state.rs`, `tests/window/cases/diverged.ps1`.

**Interfaces, produces:** `pub enum Combine { Ask, Merge, Rebase }` (default `Ask`) in `state.rs`, and `State.combine: Combine`, stored as `combine=ask|merge|rebase`.

- [ ] Write the suite test: `parse("combine=rebase")` gives `Rebase`. An unknown value and an old file without the line give `Ask`. `parse(&format(&state))` gives the same state.
- [ ] Run it. Expected: it does not compile.
- [ ] Add the field. `save_state` must not replace it with a default.
- [ ] `App::combine` in `sync.rs`: with `Merge` or `Rebase`, skip the window and continue at `match way`. With `Ask`, show the checkbox "Do not ask again", off at first. Store the choice only after a button, not after Cancel.
- [ ] A right-click on "Pull" opens a menu with "Ask Each Time", "Merge", "Rebase", and "✓" at the current one.
- [ ] Extend `diverged.ps1`: check the box and press "Rebase". A second diverged pull shows no window and ends with a straight history. The menu shows the mark. "Ask Each Time" brings the window back. Cancel with the box checked stores nothing.
- [ ] Run the suite and `diverged`, `push`, `rebase`. Expected: all pass.
- [ ] Commit: `feat: remember merge or rebase for a pull`.

### Task 3: Record the Git commands

**Files:** create `src/console.rs`. Modify `src/git.rs`, `src/remotes.rs`, `src/lib.rs`. Test: create `tests/suite/console.rs`.

**Interfaces, produces:**

```rust
// git.rs
pub type Recorder = Arc<dyn Fn(Command) + Send + Sync>;
pub struct Command { pub args: Vec<String>, pub input: Vec<u8>, pub output: String, pub ok: bool }
impl Git { pub fn recorded(&self, recorder: Recorder) -> Git; }   // `execute` calls it after each command

// console.rs
pub const MAX_OUTPUT: usize = 20_000;   // characters of one command
pub const MAX_ACTIONS: usize = 200;
pub fn text(command: &Command) -> String;

// remotes.rs
pub fn hide_passwords(text: &str) -> String;   // in each URL of the text
```

- [ ] Write the tests:
  - A commit of a file through `recorded` records `git commit ...` with its output, and no `-c i18n...`.
  - `text` shows a path list from the input as up to 10 names, and then `and 3 more` for 13 names. For `apply`, it shows `(patch)` and no line of the patch.
  - Quotes appear around an argument with a space.
  - `https://ann:secret@host/x` appears without `secret` in the arguments and in the output. This includes two URLs in one line, and a quote directly before the URL.
  - An output of 30,000 characters that has Chinese text is cut at 20,000 without a panic.
  - A command that Git refuses has `ok == false` and its error text.
- [ ] Run them. Expected: they do not compile.
- [ ] Implement. `execute` records each end of a command, also a cancel and a failed start. Without a recorder, it does not copy the input.
- [ ] Run the suite. Expected: all pass.
- [ ] Commit: `feat: record the Git commands of an action`.

### Task 4: The Console tab

**Files:** create `src/app/console_panel.rs`, `ui/console.slint`. Modify `src/app.rs` (`run_in`), `ui/main.slint`, and the window tests that press "Hide Log" or "Show Log". Test: create `tests/window/cases/console.ps1`.

**Interfaces, consumes:** `Recorder`, `console::text`. **Produces:** `ConsoleRow { heading: string, text: string, failed: bool }`.

- [ ] Write `console.ps1`. A commit gives an entry with "Commit" and `git commit`. A commit with a failing hook gives an entry with the text of the hook. During a slow hook, the earlier commands of the action already show. After a start of another repository, the old entry shows the name of the first one. "Clear" empties the list. "Hide" and "Show" work, and the filters show only with the log.
- [ ] Run it on the current build. Expected: FAIL, "not found: Console".
- [ ] `run_in` gives the job a recorded `Git`. The recorder sends each command to the window thread. Each action is one row in a `ListView` with a read-only `TextInput`, so the user can select text. A failed action has `Theme.error`. If the list was at its end, it stays there.
- [ ] Run the suite and all window tests that use the log. Expected: all pass.
- [ ] Commit: `feat: show the Git commands of each action in a console`.

### Task 5: Save an edit

**Files:** create `src/edit.rs`. Modify `src/lib.rs`. Test: create `tests/suite/edit.rs`.

**Interfaces, produces:**

```rust
/// What the app knows about the file on disk below an edit.
#[derive(Clone)]
pub struct Base { bytes: Vec<u8>, encoding: Encoding }

/// Returns nothing if the app must not edit this file: a link, a binary file, or a text that does not encode back.
pub fn open(git: &Git, path: &str) -> Option<(String, Base)>;

pub enum Saved { Done(Base), Changed, Gone, Conflicts }
pub fn save(git: &Git, path: &str, base: &Base, text: &str, replace: bool) -> Result<Saved, GitError>;
```

- [ ] Write the tests:
  - Each of UTF-8, UTF-8 with a mark, UTF-16 LE, UTF-16 BE, and GBK: open, change one line, save. Only the bytes of that line differ.
  - A file with mixed line ends keeps the line end of each other line.
  - `save` with the same text does not change the time of the file.
  - After a change of another program, `save` gives `Changed`, and the file has the bytes of the other program. With `replace`, it gives `Done`.
  - A deleted file gives `Gone`, also with `replace`, and the file does not exist after it.
  - A file with conflicts in the index gives `Conflicts`, also with `replace`, and the markers stay.
  - A character that GBK does not have, and a read-only file, give an error, and the bytes stay.
  - `open` gives nothing for a link and for a binary file. The same is true for a text that does not encode back to its bytes.
- [ ] Run them. Expected: they do not compile.
- [ ] Implement with `decode_exact` and `encode`. Encode before the write, so that an error cannot leave an empty file. Look for conflicts with `git ls-files -u`. Write in place, as `merge::apply` does.
- [ ] Run the suite with Git 2.34, 2.53, and 2.56. Expected: all pass.
- [ ] Commit: `feat: save an edit without a change of other bytes`.

### Task 6: An editable right side

**Files:** modify `src/editor.rs`, `src/app/merge_view.rs`, `src/app.rs`.

**Interfaces, produces:**

```rust
impl Editor {
    /// Was only for three panes. Now it also updates two.
    pub fn realign(&mut self, sides: &[&Side], buttons: &[merge::Block]);
    pub fn is_editable(&self) -> bool;
}
/// Joins a gap above line 1 with the one below it, for an editable pane.
fn gaps_below(side: &Side) -> Vec<(usize, usize)>;
```

- [ ] Write the unit test: `gaps_below` turns `[(0, 2), (1, 3), (5, 1)]` into `[(1, 5), (5, 1)]`, and `[(0, 2)]` into `[(1, 2)]`.
- [ ] Run it. Expected: it does not compile.
- [ ] If all panes are read-only, `show` uses `shift`. If not, it uses `gaps_below`. `set_blocks` puts the symbols of a block at the top at line 1 (`saturating_sub`).
- [ ] `realign` clears the word marks, because the text can keep old ones.
- [ ] Space on an editable pane only types. Ctrl+Space sends `EditorKey::Space` on each pane, and its `WM_CHAR` types nothing.
- [ ] Run the unit tests and the window tests `merge`, `parts`, `words`, `revert-block`. Expected: all pass. Task 7 changes `parts` to Ctrl+Space, because the pane is editable then.
- [ ] Commit: `feat: prepare the diff for an editable side`.

### Task 7: Edit in the diff

**Files:** create `src/app/edit_view.rs`. Modify `src/app.rs`, `src/app/view.rs`, `src/app/merge_view.rs` (close), `src/app/commit_tab.rs`, `src/win.rs` (a new event for the loss of the focus), `ui/dialog.slint` (a third button). Test: create `tests/window/cases/edit.ps1`, `tests/window/cases/edit-outside.ps1`.

**Interfaces, consumes:** `edit::{open, save, Base, Saved}`, `Editor::{text, lock, realign, is_editable}`. **Produces:**

```rust
/// The open edit. `App.edit: RefCell<Option<Edit>>`.
struct Edit { path: String, entry: Entry, base: Base, dirty: bool, failed: bool, count: u64 }
impl App {
    /// The automatic save. It shows no question and no error, only "Not saved" in the title.
    async fn autosave(self: Rc<Self>);
    /// The save before an action. Shows the questions. Returns false if the app must stay where it is.
    async fn settle_edit(self: &Rc<Self>) -> bool;
}
```

Rules that the code must follow:

- `count` goes up with each change. If `count` is the same as at the start of a save, the save clears `dirty`. If `count` is the same as at the start of a diff, the diff updates the colors. If not, both leave everything as it is.
- Only one save runs at a time. `settle_edit` waits for a running one.
- `autosave` shows the question about an outside change only once. After "Cancel" it is quiet.
- `settle_edit` runs at the start of `run_in`, `commit`, `revert_block`, `open_view`, and `open`. It also runs before a change of Diff, File, or Ignore Spaces, and before the window closes. Without an open change, `open_view` stays synchronous as today.
- A refresh calls `autosave` first. While the edit is dirty, it does not call `load_view` or `clear_view`.
- `show_loaded` with the same view and the same text calls `realign`, so Undo stays. With another text, it calls `show`, so Undo is empty.
- While the view is open, the diff uses `Edit.entry`. This is also true for a file that left the list.
- `run_in` locks the right side, and unlocks it at its end.

- [ ] Write `edit.ps1`: type in the right side, wait, and the disk has the text. Ctrl+Z and a pause bring the old bytes back, and the file leaves the list. Type and commit at once, and the commit has the text. Type and click another file, and the disk has the text. Type and close, and the disk has the text. Enter in a file with Windows line ends writes `\r\n`. Typing without a pause for three seconds loses no character. The left side and the "File" view accept no text.
- [ ] Write `edit-outside.ps1`: another program changes the file during an edit. "Cancel" keeps both texts and shows "Not saved". A click on another file asks again. "Load from Disk" shows the new text, and Ctrl+Z does not bring the old one back. "Replace" writes the edit. A deleted file gives no "Replace". A locked file shows the reason only once, and saves by itself after the lock is gone. A merge with a conflict in that file, started in a terminal, keeps its markers.
- [ ] Run both on the current build. Expected: FAIL, because the right side accepts no text.
- [ ] Implement.
- [ ] Measure with a file of 10,000 lines and 1,000 changes: the window thread is not busy for more than 50 ms after a save. If it is longer, fix it before the next task.
- [ ] Run the suite and all window tests. Expected: all pass.
- [ ] Commit: `feat: edit a changed file in the diff`.

### Task 8: Checks during an edit

**Files:** modify `src/app/commit_tab.rs`, `src/app/edit_view.rs`. Test: unit tests in `commit_tab.rs`, and `tests/window/cases/edit.ps1`.

**Interfaces, produces:** `CommitTab.kept: Option<Kept>`, with the path, the check, and the `Choice` of the file in the editor. `CommitTab::keep_checks(path: Option<&str>)` sets the file, and `None` forgets it.

- [ ] Write the unit tests: an unchecked file leaves the status and comes back unchecked. A file with one of two blocks checked comes back with the same block checked. Without `keep_checks`, a new file is checked as today. After `keep_checks(None)`, nothing is remembered.
- [ ] Run them. Expected: FAIL, the file comes back checked.
- [ ] Implement in `set_status`. If the kept path has a choice, `part_paths` also returns it.
- [ ] Before a commit, compare the choice before and after `settle_edit`. If the file has a dash and its blocks changed, stop with "The blocks of <path> changed. Look at the checkboxes again."
- [ ] Extend `edit.ps1`: with one of two blocks checked, edit the checked one and press "Commit" at once. The message appears, and there is no new commit. A second "Commit" without a checked block stays off.
- [ ] Run the suite and `edit`, `parts`. Expected: all pass.
- [ ] Commit: `fix: keep the checks of a file during an edit`.

### Task 9: Rows of a block

**Files:** modify `src/part.rs`, `src/commit.rs`. Test: `tests/suite/part.rs`.

**Interfaces, produces:**

```rust
/// Splits a block into its rows. Each row is a block with its own numbers. Returns nothing if a line has no line end.
pub fn rows(block: &Block) -> Option<Vec<Block>>;

pub struct Unit { pub block: usize, pub row: Option<usize>, pub hunk: Hunk, pub checked: bool }
impl Choice {
    pub fn units(&self, blocks: &[Block]) -> Vec<Unit>;
    pub fn flip(&mut self, block: usize, row: Option<usize>);
    /// Splits the blocks of these rows, and checks the rows. Returns false if one of the blocks cannot split.
    pub fn include(&mut self, blocks: &[Block], rows: &[(usize, usize)]) -> bool;
    pub fn join(&mut self, block: usize);
    pub fn select(&self, blocks: &[Block]) -> Option<Vec<Block>>;   // was: positions
}
pub enum Half { Old, New }
/// Returns the block and the row of each of these lines. Lines start at 1.
pub fn rows_at(blocks: &[Block], half: Half, lines: RangeInclusive<usize>) -> Vec<(usize, usize)>;
pub fn patch(path: &str, chosen: &[Block], reverse: bool) -> Vec<u8>;   // was: blocks and positions
```

The numbers of row `i` in a block with `o` old and `n` new lines: if `i < o`, `old_start + i` with 1 line. If not, the line before it with 0 lines, which is `old_start + o - 1` for `o > 0` and `old_start` for `o == 0`. The same rule gives the new side.

- [ ] Write the tests with real commits. In each, compare the committed file with the expected bytes, and the file on disk with its old bytes:
  - Three changed lines, only row 2.
  - Rows 1 and 3, with row 2 skipped.
  - Three old lines and one new line, only row 3, which only deletes.
  - One old line and three new lines, only row 3, which only adds.
  - Only new lines, rows 1 and 3.
  - Two equal rows `}`, only the second one.
  - A split block below a skipped block that adds two lines.
  - Windows line ends with both values of `core.autocrlf`, and a renamed file.
  - A block at the end of a file without a line end: `rows` gives nothing, and `include` gives false and changes nothing.
  - `include` on a split block adds rows and keeps the other checks. On other blocks, the check stays.
  - `carry` keeps the split of the same block, and drops it after a change of one line.
  - If a split block with a checked row changed, `select` gives nothing.
  - `join`: all rows checked gives a checked block, and some rows give an unchecked block.
- [ ] Add a test with 500 random pairs of files and random rows (a fixed seed, no dependency). The expected file comes from a simple loop over the rows in the test, and not from `part.rs`. Use `git apply --cached` on one repository, so that it ends in about a minute.
- [ ] Run them. Expected: they do not compile.
- [ ] Implement. Change `commit.rs`, `part::revert`, and the callers of `Choice::flip` and `Choice::checks`.
- [ ] Run the suite with Git 2.34, 2.53, and 2.56. Expected: all pass.
- [ ] Commit: `feat: commit single rows of a block`.

### Task 10: Split from the menu

**Files:** modify `src/editor.rs`, `src/app.rs`, `src/app/commit_tab.rs`, `src/app/edit_view.rs`, `README.md`, `CHANGELOG.md`, `docs/roadmap.md`, `docs/manual-checklist.md`. Test: create `tests/window/cases/lines.ps1`.

**Interfaces, consumes:** `Choice::{units, include, join, flip}`, `rows_at`, `settle_edit`. **Produces:**

```rust
pub enum EditorEvent { /* ... */ Check { pane: usize, line: usize }, Menu { pane: usize, x: i32, y: i32 } }
impl Editor {
    pub fn set_blocks(&mut self, units: &[Unit]);          // with an arrow at the first unit of each block
    pub fn selected_lines(&self, pane: usize) -> RangeInclusive<usize>;   // from 1, without the empty line at the top
    pub fn command(&self, pane: usize, command: EditCommand);   // Undo, Redo, Cut, Copy, Paste, SelectAll
}
```

- [ ] Write `lines.ps1`: select line 2 of a block with three lines, and use the menu entry. The commit has only that line. The checkbox of a row with only an old line is on the left side, and a click works. The menu works on a selection on the left side. "Join Lines" gives one checkbox. The entry on a block without a last line end shows the reason. An edit in the block removes the split. Copy and Paste in the menu work, and they are off on a read-only side. A selection that ends at the start of a line does not include that line.
- [ ] Run it on the current build. Expected: FAIL, "no dialog Menu".
- [ ] Turn off the menu of Scintilla (`SCI_USEPOPUP`), and send `Menu` for a right-click and for the menu key. The menu runs `settle_edit` before a split.
- [ ] Update the documents. Mark the four features in the roadmap under a new heading "0.6.0". Add the cases of this plan to the manual checklist, and correct its line about Space.
- [ ] Run the suite with the three Git versions, and all window tests. Expected: all pass.
- [ ] Commit: `feat: split a block into lines from the menu`.

## At the end

- One fresh reviewer for the complete branch, in a separate clone. The review focus above is its list.
- Measure the size of the program and the private memory in the large test repository.
- Then the question about the merge into `main`. No push and no version number without the user.
