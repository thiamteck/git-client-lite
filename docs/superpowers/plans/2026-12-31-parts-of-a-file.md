# Release 0.4.0 Parts of a File Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Commit or revert single blocks of a file, and highlight the changed words in a line.

**Architecture:** `src/diff.rs` keeps the text of each block, and not only its line numbers. The new module `src/part.rs` has all rules for a part of a file: the patch for Git, the choice of the user, and the revert of a block. `CommitTab` keeps one `Choice` for each file with a dash. The editor gets two margins with symbols, and sends the clicks as events. The new module `src/words.rs` compares two lines.

**Tech Stack:** Rust 1.100.1 (through mise), Slint 1.19.1, Scintilla 5.6.7. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-31-parts-of-a-file-design.md`

## Decisions of this plan

1. The app writes the head of the patch itself: `--- a/<path>` and `+++ b/<path>`, each with a tab at the end. So a rename needs no special patch. Tested with spaces, brackets, and Chinese names in Git 2.34.1 and 2.56.1. Windows does not allow the characters that Git must quote.
2. For a renamed file, `git update-index --index-info` first puts the old content at the new path in the temporary index.
3. A revert runs `git apply` on the file on disk. The app keeps the bytes from before. If a line outside the block changed, it writes them back and shows an error. This happens with mixed line ends and `core.autocrlf=true`.
4. If a file has no Windows line end, the revert runs with `-c core.autocrlf=input`. Git then keeps the Unix line ends.
5. The symbols are Scintilla markers in two new margins of the right pane, because the text margin already has the line numbers in some files.
6. A diff with a NUL byte in a block gets no checkboxes. This covers UTF-16.

## Global Constraints

- Windows only. The app needs Git 2.34 or later. Run the suite with 2.34.1, 2.53.0, and 2.56.1.
- `unsafe` code lives only in `src/editor.rs` and `src/win.rs`.
- Every `git` call goes through `Git`. Reads run through `App::read`. Changes run through `App::write`.
- After each question, compare `App::root()` with its value before the question.
- Every `git apply` has `--unidiff-zero --whitespace=nowarn --no-ignore-whitespace`, and reads the patch from its input.
- Window tests run only on invisible desktops.
- No commit contains a change that the user did not see as checked. No revert changes a line outside its block.
- The program stays below 20 MB, and below 60 MB of private memory with 60,000 commits. A diff with 10,000 changed lines loads at most 100 ms slower than in 0.3.0.

## Review Focus

- A block after a skipped block with another number of lines: the content must land at the right line (Task 1).
- Equal blocks, such as `}`, and another program that adds one more (Task 2).
- A file that another program changes between the click and the action (Tasks 3 and 4).
- Mixed line ends, and a last line without a line end (Task 4).
- A click on a block during a refresh (Task 5).
- A new choice in the list for the file that the view shows (Task 5).

---

### Task 1: Blocks with their text, and the patch

**Files:**
- Modify: `src/diff.rs`, `src/git.rs`, `src/lib.rs`
- Create: `src/part.rs`, `tests/suite/part.rs` (add `mod part;` to `tests/suite/main.rs`)

**Interfaces:**
- Produces, in `diff.rs`: `#[derive(Clone, Debug, PartialEq)] pub struct Block { pub hunk: Hunk, pub lines: Vec<u8> }`. `lines` has the lines after the `@@` line, with `-`, `+`, and `\ No newline at end of file`.
- Produces: `pub fn parse_blocks(diff: &[u8]) -> Vec<Block>`, and the field `FileDiff::blocks: Vec<Block>`. If one side is missing, `FileDiff::blocks` is empty.
- Produces: `pub fn worktree_blocks(git: &Git, entry: &Entry) -> Result<Vec<Block>, GitError>`. It runs only the diff of `worktree_diff`. Both use one function for the arguments.
- Produces, in `git.rs`: `pub fn run_input(&self, args: &[&str], input: Vec<u8>) -> Result<Vec<u8>, GitError>`.
- Produces, in `part.rs`: `pub fn patch(path: &str, blocks: &[Block], chosen: &[usize], reverse: bool) -> Vec<u8>`, and `pub fn has_parts(kind: &Kind, blocks: &[Block]) -> bool` (modified or renamed, at least one block, no NUL byte).

- [ ] **Step 1: Write the failing tests**

```rust
const OLD: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n";
/// Three blocks: three new lines, one deleted line, one new line.
const NEW: &str = "1\n2\nA\nB\nC\n3\n4\n5\n7\n8\nNEW\n9\n10\n11\n12\n";

#[test]
fn a_block_lands_at_its_own_line() {
    let cases: [(&[usize], &str); 5] = [
        (&[0], "1 2 A B C 3 4 5 6 7 8 9 10 11 12"),
        (&[1], "1 2 3 4 5 7 8 9 10 11 12"),
        (&[2], "1 2 3 4 5 6 7 8 NEW 9 10 11 12"),
        (&[1, 2], "1 2 3 4 5 7 8 NEW 9 10 11 12"),
        (&[0, 2], "1 2 A B C 3 4 5 6 7 8 NEW 9 10 11 12"),
    ];
    // For each case: apply `patch("f", &blocks, chosen, false)` with `--cached`, and compare `git show :f`.
}

#[test]
fn a_reversed_block_fits_the_file_on_disk() {
    // For each block alone: `patch("f", &blocks, &[i], true)` with `git apply --reverse` on disk.
    // 0: "1 2 3 4 5 7 8 NEW 9 10 11 12"
    // 1: "1 2 A B C 3 4 5 6 7 8 NEW 9 10 11 12"
    // 2: "1 2 A B C 3 4 5 7 8 9 10 11 12"
}
```

Also: `a_patch_takes_special_names` with the paths `two words`, `中文 [1].txt`, and `dir/b c`. `blocks_have_their_text`: a last line without a line end keeps `\ No newline at end of file` in `lines`, and a content line `@@ -1 +1 @@` does not start a block. `has_parts` is false for `Kind::Added`, for no block, and for a UTF-16 file.

- [ ] **Step 2: Run them.** `mise exec -- cargo test --test suite part::`. Expected: they do not compile.
- [ ] **Step 3: Implement.** Count the lines of a block from its `@@` line, so that content cannot end it. For the line numbers: a commit patch keeps `old_start` and sets the new start from the chosen blocks before it. A reverse patch keeps `new_start` and sets the old start from the chosen blocks before it. For an empty range, Git gives the line before it.
- [ ] **Step 4: Run them again.** Expected: PASS, with all three Git versions.
- [ ] **Step 5: Commit.** `feat: keep the text of each block, and build a patch from some of them`

### Task 2: The choice of the user

**Files:** Modify `src/part.rs`. Test: `tests/suite/part.rs`.

**Interfaces:**
- Produces: `#[derive(Clone, Debug, PartialEq)] pub struct Choice(Vec<(Vec<u8>, bool)>)`, the text of each block and its check, in the order of the file.
- `Choice::new(blocks: &[Block], checked: bool) -> Choice`
- `Choice::flip(&mut self, i: usize)`, `Choice::checks(&self) -> Vec<bool>`
- `Choice::state(&self) -> Option<bool>`: all checked, none checked, or `None` for a mix. Without blocks, it is `Some(false)`.
- `Choice::carry(&self, blocks: &[Block]) -> Choice`: the choice after a change of the file.
- `Choice::select(&self, blocks: &[Block]) -> Option<Vec<usize>>`: the positions for the commit. If a checked block is gone, or the choice is not clear, it is `None`.

- [ ] **Step 1: Write the failing tests.** Use a helper that makes blocks from texts.

| Test | Choice | Blocks now | `carry` | `select` |
|---|---|---|---|---|
| `keeps_the_choice_of_moved_blocks` | `a` on, `b` off | `b`, `a` | off, on | `[1]` |
| `a_new_block_starts_unchecked` | `a` on, `b` off | `a`, `x`, `b` | on, off, off | `[0]` |
| `a_checked_block_that_is_gone_stops_the_commit` | `a` on, `b` off | `b` | off | `None` |
| `equal_blocks_keep_their_order` | `}` off, `}` on | `}`, `}` | off, on | `[1]` |
| `another_equal_block_makes_the_choice_unclear` | `}` off, `}` on | `}`, `}`, `}` | off, off, off | `None` |
| `more_equal_blocks_are_never_clear` | `}` on, `}` on, `b` off | `}`, `}`, `}`, `b` | off, off, off, off | `None` |

If the number of equal blocks changed and one of them was checked, the app cannot know which ones the user means. So `carry` clears all of them, and `select` gives `None`.

- [ ] **Step 2: Run them.** Expected: they do not compile.
- [ ] **Step 3: Implement**, with one function that maps old blocks to new ones and that both methods use.
- [ ] **Step 4: Run them again.** Expected: PASS.
- [ ] **Step 5: Commit.** `feat: keep the choice of blocks after a change of the file`

### Task 3: Commit some blocks

**Files:** Modify `src/commit.rs`, `src/app/commit_tab.rs` (the call only). Test: `tests/suite/commit.rs`.

**Interfaces:**
- Consumes: `worktree_blocks`, `patch`, `Choice::select`, `run_input`.
- Produces: `pub fn commit(git: &Git, entries: &[Entry], parts: &HashMap<String, Choice>, message: &str, amend: bool) -> Result<(), GitError>`. The key is the path. Without parts, nothing changes in its behavior.

- [ ] **Step 1: Write the failing tests**
  - `commits_only_the_checked_blocks`: two blocks in `a`, the second one checked, and a complete file `b`. `HEAD:a` has only the second block, `HEAD:b` is complete, `a` on disk has the same bytes, and the status is ` M a`.
  - `commits_a_block_of_a_renamed_file`: `git show --name-status -M` gives `R`, the other block is still open, and the status has no deleted file.
  - `amends_with_a_block`.
  - `a_failed_hook_keeps_the_index_and_the_file`: compare `git diff --cached` and the bytes on disk before and after.
  - `a_changed_block_stops_the_commit`: change the checked block on disk after the choice. The error is `The checked blocks changed in:\na\nLook at the changes again.`, and `HEAD` is the same.
  - `a_block_keeps_windows_line_ends`: with `core.autocrlf=true` and CRLF on disk, the commit has LF, and the disk is the same.
- [ ] **Step 2: Run them.** Expected: they do not compile.
- [ ] **Step 3: Implement.** A part needs the temporary index. Read all blocks and test all choices before the first change. After `reset`, treat an entry with a part in this way: for a rename, `ls-tree HEAD -- <from>` gives the mode and the hash for `update-index --index-info`. Then run `apply --cached` for the patch.
- [ ] **Step 4: Run the complete suite.** Expected: PASS.
- [ ] **Step 5: Commit.** `feat: commit only the checked blocks of a file`

### Task 4: Revert one block

**Files:** Modify `src/part.rs`. Test: `tests/suite/part.rs`.

**Interfaces:**
- Produces: `pub fn revert(git: &Git, entry: &Entry, block: &Block) -> Result<(), GitError>`.

- [ ] **Step 1: Write the failing tests**
  - `reverts_only_one_block`: the middle block of `NEW` from Task 1.
  - `a_moved_block_is_not_reverted`: add two lines at the top after the diff. The error is `The file changed. Look at the block again.`, and the disk is the same.
  - `keeps_unix_line_ends`: `core.autocrlf=true`, LF on disk. No CR after the revert.
  - `does_not_change_mixed_line_ends`: `core.autocrlf=true`, and CRLF only in some lines. The error is `Git changes the line ends of other lines in this file. Revert the block in an editor.`, and the bytes on disk are the same.
  - `reverts_the_last_line_without_a_line_end`.
  - `the_last_block_removes_the_file_from_the_list`: also with a staged version. The status is empty.
  - `a_renamed_file_stays_renamed`: revert its only block. The status is `R`.
- [ ] **Step 2: Run them.** Expected: they do not compile.
- [ ] **Step 3: Implement.** Compare `hunk` and `lines` of the block with a fresh `worktree_blocks`. Compare the bytes before and after the block with the old bytes. If no block is left and the file is not renamed, run `reset --quiet` for its path.
- [ ] **Step 4: Run them again.** Expected: PASS, with all three Git versions.
- [ ] **Step 5: Commit.** `feat: revert one block of a file`

### Task 5: Checkboxes in the diff, and the dash in the list

**Files:** Modify `src/editor.rs`, `src/app.rs`, `src/app/commit_tab.rs`, `src/app/view.rs`. Test: the unit tests of `commit_tab.rs`.

**Interfaces:**
- Produces, in `editor.rs`: `pub fn set_blocks(&mut self, hunks: &[Hunk], checks: &[bool])`. An empty list removes both margins. It changes neither the text nor the scroll position. `EditorEvent::Block(usize)` has the position of the block.
- Produces, in `CommitTab`: `parts: HashMap<String, Choice>`. A path is in it only while its state is a mix, and `checks` is then `true`.
- Produces, in `App`: `shown_blocks: RefCell<Option<(String, Vec<Block>)>>`. If the user cannot choose blocks, it is `None`.
- `commit_rows` gets `parts: &HashMap<String, Choice>` after `checks`.

- [ ] **Step 1: Write the failing unit tests.** `a_file_with_some_blocks_has_a_dash`: the file, its folder, and the group are `Mixed`, and `count` is the number of files. `a_click_on_a_dash_checks_all_blocks`: put the logic of `toggle` into a method `CommitTab::toggle(row)` without a window, and test dash, all, none. `a_choice_without_a_checked_block_clears_the_file`.
- [ ] **Step 2: Run them.** Expected: they do not compile.
- [ ] **Step 3: Implement the list.** `toggle` removes the parts of all files that it changes. The job that reads the status also reads `worktree_blocks` for the paths in `parts`. The result then goes through `carry`. Remove a part whose file is gone or is not modified or renamed anymore.
- [ ] **Step 4: Implement the editor.** Margins 2 and 3 have the type `SC_MARGIN_SYMBOL` and their own marker masks. A deleted block has its symbol at the line above the gap. If the gap is above line 1, the empty first line has it. `SCN_MARGINCLICK` also has the number of the margin, so add the missing fields to `Notification`.
- [ ] **Step 5: Connect both.** Call `set_blocks` after each load of a worktree diff. This includes a load without a change of the text. Remove the blocks for a commit, a stash, a file, and a merge. If `Status::is_open()` is true, remove them too. A click on a file in the list also updates the open diff.
- [ ] **Step 6: Window test.** A new script `parts.ps1`: check one of three blocks, look at the dash, commit, and compare `git show`. Edit the file in between, and test that the choice stays. Expected: 0 failures.
- [ ] **Step 7: Commit.** `feat: choose the blocks of a commit in the diff`

### Task 6: Revert arrow, and Space

**Files:** Modify `src/editor.rs`, `src/app.rs`, `src/app/commit_tab.rs`.

**Interfaces:**
- Consumes: `part::revert`, `set_blocks`, `shown_blocks`.
- Produces: `EditorEvent::Revert(usize)`. Space in a pane with blocks sends `EditorEvent::Block` for the block at the caret.

- [ ] **Step 1: Implement.** The question is "Revert this block?", with the text `<path>\n\nThis discards the change. You cannot undo it.` and the button "Revert". A block at the caret is one whose lines or gap contain the screen line of the caret, on either side.
- [ ] **Step 2: Window test** in `parts.ps1`: revert the middle block with the mouse, answer with Cancel first, and then with Revert. Change the file while the question is open: the error appears, and the file is the same. Space changes the check. Expected: 0 failures.
- [ ] **Step 3: Commit.** `feat: revert a block with an arrow in the diff`

### Task 7: Changed words

**Files:** Create `src/words.rs`. Modify `src/diff.rs`, `src/editor.rs`, `src/app.rs`, `src/lib.rs`. Test: unit tests in `src/words.rs`.

**Interfaces:**
- Produces: `pub fn changed(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>)`, byte ranges in each line.
- Produces: `FileDiff::words: [Vec<(usize, Range<usize>)>; 2]`, the line from 0 and the range in it. `Pane` gets `words: &[(usize, Range<usize>)]`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn finds_changed_words() {
    assert_eq!(changed("return items.size();", "return items.count();"), (vec![13..17], vec![13..18]));
    assert_eq!(changed("a b", "a x b"), (vec![], vec![2..4]));
    assert_eq!(changed("same", "same"), (vec![], vec![]));
    // Nothing is equal except a space, so only the line has a color.
    assert_eq!(changed("one two", "three four"), (vec![], vec![]));
    // Each Chinese character counts as one word. Each has 3 bytes.
    assert_eq!(changed("订单号", "订货号"), (vec![3..6], vec![3..6]));
}
```

Also: `a_long_line_has_no_words` with 1,001 characters, and in `tests/suite/diff.rs` `pairs_the_lines_of_a_block`: a block with one old and two new lines has words only in the first new line.

- [ ] **Step 2: Run them.** Expected: they do not compile.
- [ ] **Step 3: Implement.** A word is a run of letters, digits, and `_`, a run of spaces, or one other character. Remove the equal start and end first. Then find the longest common sequence. If the rest has more than 200 words on both sides, the complete rest is one changed range. Join ranges that touch.
- [ ] **Step 4: Show them** with an indicator under the text, in a stronger color than `Mark::Changed`. The merge screen passes an empty list.
- [ ] **Step 5: Run the tests, and measure** a diff with 10,000 changed lines against 0.3.0. Expected: PASS, and at most 100 ms more.
- [ ] **Step 6: Commit.** `feat: highlight the changed words in a line`

### Task 8: Documents and final checks

- [ ] README: one part about blocks, with a new screenshot from the example project.
- [ ] Manual checklist: blocks, the dash, a revert, mixed line ends, a hook, and another scale of the monitor.
- [ ] Roadmap: tick the three items of 0.4.0. Move "Commit single lines" to "Not in a release yet", under "Commit".
- [ ] Run the complete suite with all three Git versions, clippy, and all window tests with the release build. Measure size and memory.
- [ ] Commit. `docs: describe the parts of a file`

The version number, a merge, a tag, and a push are not part of this plan. The owner decides them.
