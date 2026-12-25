# Git Client Lite Stage 3 Merge Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Merge a branch into the current branch, and solve the conflicts in three panes: yours, result, theirs.

**Architecture:** A new module `src/merge.rs` holds the merge logic as plain functions without a window. The editor gets an editable middle pane and buttons on each conflict block. After an edit, it lines up the panes again. The app connects both in a new file `src/app/merge_view.rs`.

**Tech Stack:** Rust 1.100.1 (through mise), Slint 1.19.1, Scintilla 5.6.7, windows-sys 0.61. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-24-git-client-lite-design.md`, section "Merge (stage 3)"

## Decisions of this plan

The spec leaves these points open, or this plan changes them. Task 6 writes them into the spec.

1. A click on a conflicted file opens the three panes. There is no separate Merge button. Accept Yours, Accept Theirs, and Apply are above the panes. The right-click menu has both Accept commands and "Mark as Resolved".
2. Conflicted files get their own group, "Conflicts", above "Changes". This also corrects their position in the folder tree.
3. If the branches diverged, Pull asks before it merges. It never rebases, also with `pull.rebase=true`.
4. The app keeps an unfinished result in memory for each file. The user can look at another file and return. If such a result exists, the app asks before the window closes.
5. If the user edited the conflicted file in another program, Accept and Apply ask before they overwrite it.
6. The three panes and both Accept commands exist only for a merge. For a rebase, Git swaps the meaning of "yours" and "theirs", so those conflicts keep the behavior of stage 1.

## Global Constraints

- Windows only. The app needs Git 2.34 or later. Do not use `git merge-file --object-id`, because it is newer than that.
- `unsafe` code lives only in `src/editor.rs` and `src/win.rs`.
- Every `git` call goes through `Git`. No call can open a text editor.
- A failed command shows the output of Git. The app asks before it discards file content.
- "The app keeps the original encoding and line endings. If it cannot, it refuses the file."
- Run every command as `mise exec -- cargo ...`. Before each commit, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass.
- End each commit message with the attribution line that the session gives.
- Do not push.

## Facts from a test with Git 2.53

- `git merge-file -p --diff3` returns the number of conflicts as its exit code, and 255 for an error. Its marker lines use the line ends of the file.
- `git diff --no-index` returns 1 for a difference. It also returns 1 for a missing file, with an empty standard output.
- `git cat-file --filters :2:<path>` returns the content as Git writes it to disk, with `core.autocrlf` applied.
- `git diff --quiet AUTO_MERGE -- <path>` returns 0 for a file as the merge left it, and 1 after an edit.
- If that side deleted the file, `git checkout --ours` fails. `git rm --quiet --force` then removes the file and settles the conflict.
- `git merge refs/heads/side` writes the message "Merge branch 'refs/heads/side'". Pass the full name and the message.

## Review Focus

1. One side deleted the file, or both sides added it. The app shows a message or an empty base, and Accept works. Tests are in Task 2.
2. A file with a system code page, a byte order mark, or CRLF line ends stays the same outside the conflicts. Tests are in Tasks 1 and 2.
3. An edit in another program during the merge is not lost without a question. The test is in Task 2.
4. A merge that Git refuses, for example because of a changed local file or a failed hook, shows the output of Git. Tests are in Task 3.
5. A refresh, such as a switch to another window and back, does not reset the result, the cursor, or Undo. The manual test is in Task 5.

## Files

| File | Change |
|---|---|
| `src/git.rs` | A call that accepts other exit codes than 0 |
| `src/text.rs`, `src/win.rs` | Remember the encoding of a text, and write it back |
| `src/merge.rs` (new) | Load the three versions, find and take blocks, line up panes, accept, apply, abort |
| `src/branches.rs` | Merge a branch or the upstream branch |
| `src/diff.rs` | `Mark::Conflict` |
| `src/editor.rs` | Editable pane, block buttons, new line-up after an edit |
| `src/app/merge_view.rs` (new) | The three panes, Accept, Apply, and Abort in the window |
| `src/app/{branch_menu,commit_tab,view}.rs`, `src/app.rs` | Menu, Pull question, "Conflicts" group, drafts, close question |
| `ui/main.slint`, `ui/commit.slint` | Buttons above the panes, and Abort in the banner |
| `tests/suite/merge.rs` (new) and `tests/suite/{text,branches}.rs` | Tests |

---

### Task 1: Exit codes and encodings

**Files:** Modify `src/git.rs`, `src/text.rs`, `src/win.rs`. Test: `tests/suite/git.rs`, `tests/suite/text.rs`.

**Interfaces:**
- Produces: `Git::run_codes(&self, args: &[&str], codes: RangeInclusive<i32>) -> Result<Vec<u8>, GitError>`. For an exit code in `codes`, it returns the standard output.
- Produces: `#[derive(Clone, Copy, Debug, PartialEq)] pub enum Encoding { Utf8, Utf8Bom, Utf16Le, Utf16Be, CodePage }` in `src/text.rs`.
- Produces: `text::decode_exact(bytes: &[u8]) -> Option<(String, Encoding)>`. It returns `None` for a binary file, a file over `MAX_SIZE`, and a text with a NUL character. It also returns `None` for a text that does not give the same bytes again.
- Produces: `text::encode(text: &str, encoding: Encoding) -> Option<Vec<u8>>`. If the encoding cannot store the text, it returns `None`.
- Produces: `win::to_system_code_page(text: &str) -> Vec<u8>`, with `WideCharToMultiByte`.

- [ ] **Step 1: Write the failing tests**

```rust
// tests/suite/git.rs
#[test]
fn accepts_other_exit_codes() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.write("b", "two\n");
    let args = ["diff", "--no-index", "-U0", "a", "b"];
    assert!(repo.git.run(&args).is_err());
    assert!(String::from_utf8(repo.git.run_codes(&args, 0..=1).unwrap()).unwrap().contains("+two"));
    assert!(repo.git.run_codes(&["no-such-command"], 0..=0).is_err());
}

// tests/suite/text.rs
#[test]
fn writes_the_same_bytes_again() {
    let files: [(&[u8], Encoding); 4] = [
        ("a\r\n订单\n".as_bytes(), Encoding::Utf8),
        (b"\xEF\xBB\xBFa\n", Encoding::Utf8Bom),
        (b"\xFF\xFEa\0\n\0", Encoding::Utf16Le),
        (b"\xFE\xFF\0a\0\n", Encoding::Utf16Be),
    ];
    for (bytes, encoding) in files {
        let (text, found) = decode_exact(bytes).unwrap();
        assert_eq!(found, encoding);
        assert_eq!(encode(&text, found).unwrap(), bytes);
    }
}

#[test]
fn refuses_what_it_cannot_write_again() {
    assert_eq!(decode_exact(b"a\0b"), None);
    // Half of a UTF-16 character.
    assert_eq!(decode_exact(b"\xFF\xFEa\0\n"), None);
    // No Windows code page of one or two bytes has this character. With UTF-8 as the code page, it works.
    let stored = encode("\u{1F600}", Encoding::CodePage);
    assert!(stored.is_none_or(|bytes| bytes == "\u{1F600}".as_bytes()));
}
```

- [ ] **Step 2: Run them.** `mise exec -- cargo test`. Expected: the build fails, because the functions do not exist.
- [ ] **Step 3: Implement.** `encode` for `CodePage` converts, reads the bytes back with `from_system_code_page`, and compares. This finds each lost character without flags. `decode_exact` uses `decode`, finds the encoding from the first bytes and `std::str::from_utf8`, and compares the result of `encode` with the input.
- [ ] **Step 4: Run them.** Expected: all tests pass.
- [ ] **Step 5: Commit** `feat: keep the encoding of a text`

---

### Task 2: The merge logic

**Files:** Create `src/merge.rs`, `tests/suite/merge.rs`. Modify `src/lib.rs`, `tests/suite/main.rs`, `src/diff.rs`, `tests/suite/common.rs`.

**Interfaces:**
- Consumes: Task 1, `diff::{Hunk, Mark, Side, parse_hunks}`, `commit::mark_resolved`.
- Produces:

```rust
#[derive(Clone, Debug)]
pub struct Merge {
    /// The three index entries. A saved result is valid only for the same entries.
    pub id: String,
    pub yours: String,
    pub theirs: String,
    pub result: String,
    pub encoding: Encoding,
}
pub enum Loaded { Merge(Merge), Notice(String) }
/// A conflict block. All values are line numbers, and the first line is 0.
pub struct Block { pub start: usize, pub base: usize, pub middle: usize, pub end: usize }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Take { Yours, Theirs, Both }

pub fn load(git: &Git, path: &str) -> Result<Loaded, GitError>;
pub fn blocks(text: &str) -> Vec<Block>;
/// Returns the byte range to replace in `text`, and the new text for it.
pub fn take(merge: &Merge, text: &str, block: &Block, take: Take) -> (Range<usize>, String);
/// Lines up the panes: yours, result, theirs. Colors the blocks of the result with `Mark::Conflict`.
pub fn sides(git: &Git, yours: &str, result: &str, theirs: &str) -> Result<[Side; 3], GitError>;
pub fn align(yours: &[Hunk], theirs: &[Hunk]) -> [Side; 3];
pub fn edited_outside(git: &Git, path: &str) -> bool;
pub fn accept(git: &Git, path: &str, take: Take) -> Result<(), GitError>; // Yours or Theirs
pub fn apply(git: &Git, path: &str, text: &str, encoding: Encoding) -> Result<(), GitError>;
pub fn abort(git: &Git) -> Result<(), GitError>;
```

- Produces in tests: `TestRepo::merge_of(base: &[(&str, &str)], yours: &[(&str, &str)], theirs: &[(&str, &str)]) -> TestRepo`. It commits the three states and starts `git merge side`. A file that a list does not name is deleted on that side. `conflict()` uses it.

- [ ] **Step 1: Write the failing tests**

```rust
fn loaded(repo: &TestRepo, path: &str) -> Merge {
    match load(&repo.git, path).unwrap() {
        Loaded::Merge(merge) => merge,
        Loaded::Notice(text) => panic!("{text}"),
    }
}

fn taken(merge: &Merge, choice: Take) -> String {
    let mut text = merge.result.clone();
    let (range, new) = take(merge, &text, &blocks(&text)[0], choice);
    text.replace_range(range, &new);
    text
}

const BASE: &str = "one\r\ntwo\r\nthree\r\nfour\r\n";

#[test]
fn takes_each_side_of_a_block() {
    let yours = BASE.replace("two", "mine");
    let theirs = BASE.replace("two", "other").replace("four", "FOUR");
    let repo = TestRepo::merge_of(&[("a b.txt", BASE)], &[("a b.txt", &yours)], &[("a b.txt", &theirs)]);
    let merge = loaded(&repo, "a b.txt");
    let start = "one\r\n<<<<<<< yours\r\nmine\r\n||||||| base\r\ntwo\r\n=======\r\nother\r\n>>>>>>> theirs\r\n";
    assert_eq!(merge.result, format!("{start}three\r\nFOUR\r\n"));
    assert_eq!(taken(&merge, Take::Yours), "one\r\nmine\r\nthree\r\nFOUR\r\n");
    assert_eq!(taken(&merge, Take::Theirs), "one\r\nother\r\nthree\r\nFOUR\r\n");
    assert_eq!(taken(&merge, Take::Both), "one\r\nmine\r\nother\r\nthree\r\nFOUR\r\n");
}

#[test]
fn a_missing_line_end_stays_missing() {
    let repo = TestRepo::merge_of(&[("a", "x\nbase")], &[("a", "x\nmine")], &[("a", "x\nother\n")]);
    let merge = loaded(&repo, "a");
    assert_eq!(taken(&merge, Take::Yours), "x\nmine");
    assert_eq!(taken(&merge, Take::Theirs), "x\nother\n");
}

#[test]
fn both_sides_added_the_file() {
    let repo = TestRepo::merge_of(&[("x", "")], &[("x", ""), ("a", "mine\n")], &[("x", ""), ("a", "other\n")]);
    assert_eq!(taken(&loaded(&repo, "a"), Take::Both), "mine\nother\n");
}

#[test]
fn one_side_deleted_the_file() {
    let repo = TestRepo::merge_of(&[("a", "base\n"), ("x", "")], &[("x", "")], &[("a", "other\n"), ("x", "")]);
    let Loaded::Notice(text) = load(&repo.git, "a").unwrap() else { panic!() };
    assert_eq!(text, "Your branch deleted this file, and the other branch changed it. Accept one side.");
    accept(&repo.git, "a", Take::Yours).unwrap();
    assert!(!repo.git.is_on_disk("a"));
    assert_eq!(repo.sh(&["ls-files", "-u"]), "");
    abort(&repo.git).unwrap();
    assert!(repo.git.run(&["merge", "side"]).is_err());
    accept(&repo.git, "a", Take::Theirs).unwrap();
    assert_eq!(repo.sh(&["show", ":a"]), "other");
}

#[test]
fn refuses_files_that_it_cannot_write_again() {
    let notice = |yours: &[u8], theirs: &[u8]| {
        let repo = TestRepo::merge_of(&[("a", "base\n")], &[("a", yours)], &[("a", theirs)]);
        matches!(load(&repo.git, "a").unwrap(), Loaded::Notice(_))
    };
    assert!(notice(b"mine\0\n", b"other\n"));
    // Two different encodings. A file with only ASCII characters fits to each encoding.
    assert!(notice("\u{FEFF}mine\n".as_bytes(), "订单\n".as_bytes()));
    assert!(!notice("\u{FEFF}mine\n".as_bytes(), b"other\n"));
}

#[test]
fn applies_the_result() {
    let repo = TestRepo::merge_of(&[("a", "base\n")], &[("a", "\u{FEFF}mine\n")], &[("a", "other\n")]);
    let merge = loaded(&repo, "a");
    assert!(!edited_outside(&repo.git, "a"));
    apply(&repo.git, "a", "done\n", merge.encoding).unwrap();
    assert_eq!(repo.read("a"), "\u{FEFF}done\n");
    assert_eq!(repo.sh(&["status", "--porcelain"]), "M  a");
}

#[test]
fn finds_an_edit_in_another_program() {
    let repo = TestRepo::conflict();
    assert!(!edited_outside(&repo.git, "a"));
    repo.write("a", "edited\n");
    assert!(edited_outside(&repo.git, "a"));
}

#[test]
fn text_that_looks_like_a_marker_is_not_a_block() {
    assert!(blocks("Title\n=======\n>>>>>>> theirs\n<<<<<<< yours\n").is_empty());
}

#[test]
fn equal_lines_are_at_the_same_height() {
    let yours = "a\nmine\nb\nc\nd\n";
    let result = "a\n<<<<<<< yours\nmine\n||||||| base\n=======\nother\n>>>>>>> theirs\nb\nc\nnew\nd\n";
    let theirs = "a\nother\nb\nc\nnew\nd\n";
    let repo = TestRepo::new();
    let sides = sides(&repo.git, yours, result, theirs).unwrap();
    // The screen line of a text line: its number and all gaps above it.
    let row = |text: &str, side: &Side, line: &str| {
        let line = text.lines().position(|other| other == line).unwrap();
        line + side.gaps.iter().filter(|gap| gap.0 <= line).map(|gap| gap.1).sum::<usize>()
    };
    for line in ["a", "b", "c", "d"] {
        let rows = [row(yours, &sides[0], line), row(result, &sides[1], line), row(theirs, &sides[2], line)];
        assert!(rows.iter().all(|other| *other == rows[0]), "{line}: {rows:?}");
    }
    let conflict: Vec<usize> =
        sides[1].marks.iter().filter(|mark| mark.1 == Mark::Conflict).map(|mark| mark.0).collect();
    assert_eq!(conflict, [1, 2, 3, 4, 5, 6]);
}
```

  `merge_of` takes the content as `impl AsRef<[u8]>`, so that both text and bytes work.
- [ ] **Step 2: Run them.** Expected: the build fails, because `merge` does not exist.
- [ ] **Step 3: Implement `load`.**
  - `git ls-files -u -z -- <path>` gives the entries. This output is `id`.
  - If your or their entry is missing, return a notice. The three texts are the one in the test, "The other branch deleted this file, and your branch changed it. Accept one side.", and "Both branches deleted or renamed this file. Accept one side."
  - If a mode does not start with `100`, return "This is not a normal file. Accept one side, or solve the conflict in a terminal."
  - Read each version with `git cat-file --filters :<stage>:<path>` and `decode_exact`. A missing base is an empty text. For a file that `decode_exact` refuses, return "The app cannot keep the content of this file exactly. Accept one side, or edit it in another program."
  - The encoding is the one of the first version that is not plain ASCII without a mark. If another such version has a different encoding, return the same notice.
  - Write the three texts as UTF-8 into a new folder `git_path("lite-merge-<n>")`. `n` comes from a static counter, because two loads can run at the same time. Run `git merge-file -p --diff3 -L yours -L base -L theirs` with `run_codes(.., 0..=127)`. Remove the folder, also after an error.
- [ ] **Step 4: Implement `blocks` and `take`.** A block needs four marker lines in this order: `<<<<<<< yours`, `||||||| base`, `=======`, `>>>>>>> theirs`. Compare whole lines without the line end. For a block at the end of the text, look at the version that gives the last line. If that version has no line end there, `take` removes the last line end.
- [ ] **Step 5: Implement `sides` and `align`.** `sides` compares yours with the result, and theirs with the result, through `git diff --no-index -U0 --text --no-color --no-ext-diff --no-textconv` and `run_codes(.., 0..=1)`. Both run at the same time. In `align`, the result is the new side of both lists of hunks:
  - For each hunk, `extra = old_lines - new_lines` belongs to the result line at which the hunk ends.
  - At each such line, the gap in the result is the largest positive `extra` of the two sides.
  - The gap of a side at the same line is the gap of the result minus `extra` of this side. If the side has no hunk that ends there, its `extra` is 0. If a hunk of this side goes past that line, add the gap at the end of that hunk.
  - A gap above line 1 moves below line 1. The editor cannot show it, and an extra first line in an editable text is wrong.
  - Marks follow `diff::sides`. `sides` then replaces the marks inside each block of the result with `Mark::Conflict`.
- [ ] **Step 6: Implement the rest.**
  - If `git diff --quiet AUTO_MERGE -- <path>` fails, `edited_outside` returns true. Without `AUTO_MERGE`, the app cannot know it, so it also returns true.
  - `accept` runs `git checkout --ours` or `--theirs`, and then `mark_resolved`. If this side has no entry, it runs `git rm --quiet --force`. All three take the path through `run_paths`.
  - `apply` encodes the text, writes the file, and calls `mark_resolved`. If the encoding cannot store the text, it returns an error and writes nothing.
  - `abort` runs `git merge --abort`.
- [ ] **Step 7: Run all tests.** Expected: they pass.
- [ ] **Step 8: Commit** `feat: add the merge logic`

---

### Task 3: Start, pull, and abort

**Files:** Modify `src/branches.rs`, `src/app/branch_menu.rs`, `src/app/commit_tab.rs`, `ui/commit.slint`, `ui/main.slint`. Test: `tests/suite/branches.rs`, and the unit tests in both app files.

**Interfaces:**
- Consumes: `merge::abort`.
- Produces: `branches::merge(git: &Git, branch: &Branch) -> Result<(), GitError>` and `branches::merge_upstream(git: &Git) -> Result<(), GitError>`. A merge that stops with conflicts is `Ok`, because the app then shows them.
- Produces: `branches::diverged(git: &Git) -> bool`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn merges_a_branch() {
    let repo = TestRepo::new();
    repo.write("a", "a\n");
    repo.commit_all("base");
    repo.sh(&["switch", "-q", "-c", "side"]);
    repo.write("b", "b\n");
    repo.commit_all("side");
    repo.sh(&["switch", "-q", "main"]);
    repo.write("c", "c\n");
    repo.commit_all("main");
    // A tag with the same name must not win.
    repo.sh(&["tag", "side", "main"]);
    merge(&repo.git, &branch("side", None, false)).unwrap();
    assert_eq!(repo.read("b"), "b\n");
    assert_eq!(repo.sh(&["log", "-1", "--format=%s"]), "Merge branch 'side'");
}

#[test]
fn a_merge_with_conflicts_is_not_an_error() {
    let repo = TestRepo::conflict();
    let side = branch("side", None, false);
    // The merge of `conflict()` is still open, so Git refuses a second one.
    assert!(merge(&repo.git, &side).unwrap_err().output.contains("unmerged files"));
    abort(&repo.git).unwrap();
    merge(&repo.git, &side).unwrap();
    assert_eq!(merge_message(&repo.git), "Merge branch 'side'");
    assert_eq!(status::load(&repo.git).unwrap().operation, Operation::Merge);
}

#[test]
fn shows_why_git_refuses_a_merge() {
    let repo = TestRepo::conflict();
    abort(&repo.git).unwrap();
    repo.write("a", "local\n");
    let error = merge(&repo.git, &branch("side", None, false)).unwrap_err();
    assert!(error.output.contains("would be overwritten by merge"));
    assert_eq!(repo.read("a"), "local\n");
}
```

  Extend `pull_fast_forward_and_diverged` at its end: `diverged` is true, `merge_upstream` succeeds, and the last commit has two parents. Add a test with a `pre-merge-commit` hook that fails: `merge` returns the output of the hook.

  Unit tests: `menu_items` has "Merge into Current..." as its second row. `commit_rows` gives `["Conflicts", "z", "Changes", "a"]` for a modified file `a` and a conflicted file `z`, flat and as a tree. This replaces `conflicted_files_come_first`, because the group now does this job.
- [ ] **Step 2: Run them.** Expected: the build fails, because `merge` does not exist.
- [ ] **Step 3: Implement `merge` and `merge_upstream`.** Run `git merge --quiet --no-edit -m "Merge branch '<name>'" <full_ref>`. For a remote branch, the message is "Merge remote-tracking branch '<remote>/<name>'". The upstream uses `@{upstream}` without `-m`. If there was no `MERGE_HEAD` before, and `git ls-files -u` now has entries, return `Ok` in place of the error.
- [ ] **Step 4: Connect the menu and Pull.** "Merge into Current..." opens a second menu with a filter and all branches except the current one. A click starts `write("Merge", ..)`. If Pull fails and `diverged` is true, ask "Merge the remote branch?". The text is "Your branch and the remote branch both have new commits.", and the action is "Merge". Then run `merge_upstream`. Remove the constant `DIVERGED`.
- [ ] **Step 5: Add the group and Abort.** The group "Conflicts" comes first and has no checkboxes that react, also outside a merge. The banner has a button "Abort Merge...", visible only during a merge. It asks: "This discards the merge and all solved conflicts. Git cannot always restore changes that you did not commit before the merge." The new banner text for conflicts is "A merge is in progress. Select each file under Conflicts, and solve it."
- [ ] **Step 6: Clear the prepared message.** `CommitTab` remembers the message that the app put into the box. If the merge ends and the box still has this text, empty the box.
- [ ] **Step 7: Run all tests.** Expected: they pass.
- [ ] **Step 8: Commit** `feat: start and abort a merge`

---

### Task 4: The editable pane

**Files:** Modify `src/editor.rs`, `examples/editor.rs`.

**Interfaces:**
- Consumes: `merge::Block`, `merge::Take`, `diff::Side`, `Mark::Conflict`.
- Produces: `pub enum EditorEvent { Key(EditorKey), Changed, Take { line: usize, take: Take } }`. `Editor::new(parent, on_event: Rc<dyn Fn(EditorEvent)>)` replaces the callback for keys.
- Produces: `Editor::text(&self, pane: usize) -> String`.
- Produces: `Editor::replace(&self, pane: usize, range: Range<usize>, text: &str)`. One Undo step takes it back.
- Produces: `Editor::realign(&mut self, sides: &[Side; 3], blocks: &[Block])`. It changes only gaps, colors, and block buttons. Text, cursor, scroll position, and Undo stay.

- [ ] **Step 1: Split `fill_pane`.** Move the marks and gaps into `mark_pane(window, side, shift)`. `show` and `realign` both use it.
- [ ] **Step 2: Add the changes.**
  - `SCI_SETMODEVENTMASK` with `SC_MOD_INSERTTEXT | SC_MOD_DELETETEXT` gives `Changed` for a pane that is not read-only. `show` itself sends no event.
  - Send each event through `later`, because Scintilla does not allow changes inside its own notification. Extend `Notification` with the fields up to `margin` in the order of `SCNotification`.
  - `SCI_SETEOLMODE` follows the first line end in the text, so that Enter adds the right one.
  - `SCI_SETUNDOCOLLECTION` stays on. `SCI_EMPTYUNDOBUFFER` runs after the text is set, as now.
- [ ] **Step 3: Add the block buttons.** Margin 1 of the result pane is a text margin that reacts to clicks. It shows "Take Yours" at `start`, "Take Both" at `middle`, and "Take Theirs" at `end`. `SCN_MARGINCLICK` gives `Take` with the line. Without blocks, the width of the margin is 0.
- [ ] **Step 4: Go to conflicts first.** With a `Mark::Conflict` on any side, F7 and `show` use only those blocks. The color of `Mark::Conflict` is `0x45302b`.
- [ ] **Step 5: Test in a window.** Key 3 of `examples/editor.rs` shows a merge with two conflicts and connects `Take`. Run `mise exec -- cargo run --example editor`. Expected:
  - Only the middle pane accepts typing. The three buttons work, and one Ctrl+Z takes back one button.
  - Equal lines stay at the same height after a button and after typing.
  - Chinese text before a block does not move the replaced range.
- [ ] **Step 6: Run all tests, and commit** `feat: make the result pane editable`

---

### Task 5: The merge view

**Files:** Create `src/app/merge_view.rs`. Modify `src/app.rs`, `src/app/view.rs`, `src/app/commit_tab.rs`, `ui/main.slint`.

**Interfaces:**
- Consumes: everything above.
- Produces: the field `merges: RefCell<HashMap<(PathBuf, String), Draft>>` in `App`, with `struct Draft { merge: Merge, edited: bool }`. `merge.result` always has the current text of the result pane.

- [ ] **Step 1: Open the panes.** During a merge, `load_view` of a conflicted file calls `load_merge`. If a draft has the same `id`, use its text. If the panes already show this `id`, do nothing, so that a refresh does not touch the editor. A notice goes to the view area, as for a binary file.
- [ ] **Step 2: Follow the edits.** On `Changed`, copy the text into the draft at once and set `edited`. After 300 ms without a further change, compute `merge::sides` through a new read slot `Slot::Align`, and call `realign`. On `Take`, find the block at the line in the current text, and call `replace`.
- [ ] **Step 3: Add the buttons.** Above the panes: "Accept Yours", "Accept Theirs", and "Apply" as the primary button. For a notice, only the two Accept buttons are visible. The title is `<path>: Yours | Result | Theirs`. The buttons "Diff" and "File" are not visible here. The right-click menu of a conflicted file has "Accept Yours", "Accept Theirs", and "Mark as Resolved".
- [ ] **Step 4: Ask before a loss.**
  - Apply with markers in the text asks the same question as "Mark as Resolved".
  - If `edited_outside` is true, Accept and Apply ask "Replace the file on disk?" with the text "Another program changed this file after the merge started. This replaces those changes."
  - Accept with an edited draft asks "Discard your result?".
  - A close of the window with an edited draft asks "Close without Apply?". Use `on_close_requested`, keep the window, and hide it after the answer. This ends the event loop as before.
- [ ] **Step 5: Drop old drafts.** After Accept, Apply, and Mark as Resolved, remove the draft of the file. After each status, remove the drafts of this repository whose file has no conflict.
- [ ] **Step 6: Run all tests.** Expected: they pass.
- [ ] **Step 7: Test in the real window** with a throwaway repository that has these files: a normal conflict, a file with CRLF and Chinese text, a file that one side deleted, and a binary file. Expected:
  - Commit turns on after the last file is solved, and the commit has two parents.
  - Type in the result, switch to another program and back. The text, the cursor, and Undo stay.
  - Type in the result, select another file, and return. The text is still there.
  - Abort returns to the state before the merge, and the message box is empty.
  - The folder tree shows the group "Conflicts" with its folders.
- [ ] **Step 8: Commit** `feat: solve conflicts in three panes`

---

### Task 6: Documents and final check

**Files:** Modify `README.md`, `docs/manual-checklist.md`, and the spec.

- [ ] **Step 1: README.** Replace "This version cannot merge. ..." with one list entry: "Merge a branch, and solve conflicts in three panes: yours, result, and theirs." Say that rebase conflicts still need a terminal.
- [ ] **Step 2: Checklist.** Add the window tests of Tasks 4 and 5. Correct the line about a pull with new commits on both sides.
- [ ] **Step 3: Spec.** Put "Decisions of this plan" into the section "Merge (stage 3)". Correct the sentences about Pull and about a merge in progress.
- [ ] **Step 4: Full check.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and a release build. The exe stays under 20 MB. The private memory stays under 60 MB with a merge open.
- [ ] **Step 5: Commit** `docs: describe the merge`
- [ ] **Step 6: Review.** One independent review of the whole branch, and then the ponytail review. Correct the important findings. The version number, the merge into `main`, the push, and a release are separate decisions of the owner.
