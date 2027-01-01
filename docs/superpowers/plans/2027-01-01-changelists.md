# Changelists, author, and favorite branches: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user puts files and single blocks into named lists, and commits them separately. The user can set an author and a sign-off line, and mark favorite branches.

**Architecture:** `notes.rs` reads and writes the stored file. `lists.rs` has all rules for lists and blocks, without Git and without a window. The commit does not change. A file in two lists has one `Choice` for all its blocks. A row in the "Commit" tab shows some of them. So the existing patch code also commits a block from one list.

**Tech stack:** Rust 1.100.1, Slint 1.19.1, Scintilla 5.6.7, the installed Git.

**Spec:** `docs/superpowers/specs/2027-01-01-changelists-design.md`

## Global constraints

- Git 2.34 or newer. No new dependency.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.
- A refresh with 1,000 changed files in five lists takes at most 50 ms longer than in 0.6.0.
- A commit never has a block that the user did not see as checked.
- Each change is always visible in the tab, also with a damaged stored file.
- The stored file is `git-client-lite.txt` in `git.git_path(..)`. It has no content of files.
- Without a second list, the "Commit" tab looks and works as in 0.6.0. The existing tests for it do not change.
- All texts follow the simple-english rules.
- Build and test: `export CARGO_TARGET_DIR="$USERPROFILE/.cargo-target/git-client-lite"`, then `mise exec -- cargo test -j 4`. Each task ends with `cargo clippy --all-targets --locked -- -D warnings` and `cargo fmt --check`.
- Window tests run only through `tests/window/run.ps1`, at most three at a time, and not beside the suite.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed.

## Review focus

1. Two equal blocks in two lists, and a commit of one of them. The other block stays in its list. Tasks 5 and 6.
2. Another program changes a file in two lists directly before the commit. The commit stops, and nothing is committed without a check that the user saw. Task 6.
3. "Revert..." on one row of a file in two lists. The blocks of the other list keep every byte. Task 7.
4. A merge or a rebase with lists, and then an abort. The lists are the same as before. Tasks 4 and 6.
5. A stored file with a damaged line, an unknown list, or a path that is gone. The app starts and shows all changes. Tasks 1 and 4.

## Ruling before the start

The design says that a new change in the active list is checked. It also says that the rules for checkboxes in a file with a dash stay. For a new block in a file with a dash, the second rule wins: the block is not checked. This is the safe side.

---

### Task 1: The stored file, and the options of a commit

**Files:** create `src/notes.rs`, `tests/suite/notes.rs`. Modify `src/lib.rs`, `src/commit.rs`, `tests/suite/main.rs`, `tests/suite/commit.rs`, and all callers of the three commit functions.

**Interfaces, produces:**

```rust
// notes.rs
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes { pub sign_off: bool, pub stars: BTreeMap<String, bool> }   // full ref, and the choice of the user
pub fn parse(text: &str) -> Notes;           // ignores a line that it does not understand
pub fn format(notes: &Notes) -> String;      // lines `sign_off=true`, `star=refs/heads/x`, `no_star=refs/heads/main`
pub fn load(git: &Git) -> Notes;             // a missing file gives the default
pub fn save(git: &Git, notes: &Notes) -> Result<(), GitError>;   // writes `git-client-lite.txt.new`, then renames it

// commit.rs
#[derive(Clone, Debug, Default)]
pub struct Options { pub amend: bool, pub author: Option<String>, pub sign_off: bool }
pub fn commit(git, entries, parts, message, options: &Options) -> Result<(), GitError>;
pub fn commit_merge(git, message, sign_off: bool) -> Result<(), GitError>;
pub fn commit_operation(git, paths, message, sign_off: bool) -> Result<(), GitError>;
pub fn is_author(text: &str) -> bool;        // "Name <email>", both not empty, no other `<`, `>`, or line end
pub fn recent_authors(git: &Git) -> Vec<String>;   // the last 1,000 commits, the newest first, without duplicates
```

- [ ] Write the suite tests in `notes.rs`: `parse(&format(&notes)) == notes` with a branch name that has `=` and Chinese letters. `parse("star\n\0x=1\nsign_off=true")` gives only the sign-off. `save` and then `load` in a repository and in a second worktree give separate values.
- [ ] Write the suite tests in `commit.rs`: `an_author_and_a_sign_off` commits one complete file and one file with a choice of blocks. Both have the author "Sam Reader <sam@example.invalid>", the committer of Git, and exactly one line `Signed-off-by: `. An amend without an author keeps Sam and still has one line. `commit_merge` and `commit_operation` (a cherry-pick with a conflict) have the line, and the cherry-pick keeps its author.
- [ ] Write the test for `is_author`: true for `Sam Reader <sam@example.invalid>`. False for an empty text, `Sam`, `<a@b>`, `Sam <>`, `Sam <a> <b>`, and a text with a line end.
- [ ] Run them. Expected: they do not compile.
- [ ] Implement. `--author` and `--signoff` go into the arguments of both ways in `commit`.
- [ ] Run the suite. Expected: all pass.
- [ ] Commit: `feat: commit with another author and a sign-off line`.

### Task 2: The window for author and sign-off

**Files:** modify `src/app.rs`, `src/app/commit_tab.rs`, `ui/commit.slint`, `ui/dialog.slint`, `ui/main.slint`, `ui/theme.slint`. Create `tests/window/cases/author.ps1`.

**Interfaces, produces:** `App.notes: RefCell<Notes>`, loaded in `load_status` beside the status. `App::change_notes(self: &Rc<Self>, change: impl FnOnce(&mut Notes))` reads the file again, changes it, saves it, and shows an error of the save. `CommitTab.author: Option<String>`.

- [ ] Write `author.ps1`: open "Commit Options", enter `Sam`, and press "OK". The window stays and says "Use the form Name <email>." Enter the complete form, and turn on the sign-off. The text "Author: Sam Reader" is above the buttons. The commit has the author and the line. After the commit, the text is gone, and the next commit has the line but the normal author. Close the app and start it again: the sign-off is still on. During a merge, the field is off.
- [ ] Run it with the program of 0.6.0. Expected: "not found: Commit Options".
- [ ] Add a `Push` with the gear and the description "Commit Options" beside "Amend". It is selected while the sign-off is on. The window is a `Modal`.
- [ ] The arrow in the field opens `menu` with `recent_authors`, with the filter.
- [ ] A failed commit keeps the author. An open of another repository removes it.
- [ ] Run `author`, `operations`, `merge`, `rebase`, `edit-history`. Expected: all pass.
- [ ] Commit: `feat: set the author and the sign-off in the app`.

### Task 3: Favorite branches

**Files:** modify `src/branches.rs`, `src/app/branch_menu.rs`, `src/app/log_panel.rs`, `src/app/ref_actions.rs`, `src/app.rs`, `ui/menu.slint`, `ui/log.slint`, `tests/suite/branches.rs`. Create `tests/window/cases/favorites.ps1`.

**Interfaces, produces:**

```rust
// branches.rs
pub struct Branch { /* as today */ pub favorite: bool }
/// Sets `favorite`, and puts favorites first in "Local" and in each remote. All other branches keep their order.
pub fn mark_favorites(branches: &mut [Branch], stars: &BTreeMap<String, bool>);
```

`MenuItem` gets `star: int` (0 none, 1 empty, 2 full). `App::menu` gets a second callback for a click on a star. It returns the new items, and the menu stays open with the same filter and the same current row.

- [ ] Write the suite test `favorites_come_first`: local `a`, `main`, `z`, and remote `origin/b`, `origin/master`. Without stars, the order is `main`, `a`, `z`, `master`, `b`. With `z` on and `main` off, it is `z`, `a`, `main`, `master`, `b`.
- [ ] Run it. Expected: it does not compile. Implement `mark_favorites`. Expected: it passes.
- [ ] Write `favorites.ps1`: click the star of `z` in the branch menu. The menu is still open, and `z` is above `a`. Space on a branch removes its star. In the log, "Remove from Favorites" works. Rename `z` to `y`: the star is at `y`. Delete `y` in a terminal and refresh: the stored file has no `y`. The menu of "Merge into Current..." has the same order.
- [ ] Implement. After a refresh of the branches without an error, remove the stars of missing branches.
- [ ] Run `favorites`, `refs`, `delete-branch`, `open-menu`, `filters`. Expected: all pass.
- [ ] Commit: `feat: mark favorite branches`.

### Task 4: Lists with complete files

**Files:** create `src/lists.rs`, `src/app/lists.rs`, `tests/window/cases/changelists.ps1`. Modify `src/notes.rs`, `src/lib.rs`, `src/app.rs`, `src/app/commit_tab.rs`, `ui/commit.slint`.

**Interfaces, produces:**

```rust
// lists.rs
#[derive(Clone, Debug, PartialEq)]
pub struct Lists { names: Vec<String>, active: usize, files: BTreeMap<String, usize> }   // names[0] is the default, "Changes"
impl Lists {
    pub fn names(&self) -> impl Iterator<Item = &str>;      // the active list, then the others by name
    pub fn active(&self) -> &str;
    pub fn list_of(&self, path: &str) -> &str;               // the default list for an unknown path
    pub fn can_add(&self, name: &str, old: Option<&str>) -> Result<(), &'static str>;   // `old` is the name before a rename
    pub fn add(&mut self, name: &str);
    pub fn rename(&mut self, old: &str, new: &str);
    pub fn remove(&mut self, name: &str);                    // its changes go to the default list
    pub fn activate(&mut self, name: &str);                  // also removes the old active list if it is empty
    pub fn move_files(&mut self, paths: &[String], name: &str);
    pub fn update(&mut self, changed: &[&str]);              // new paths go to the active list, other paths are forgotten
    pub fn after_commit(&mut self);                          // removes lists that the commit emptied
}
```

`Notes.lists: Lists`. The lines are `list=<name>`, `active=<name>`, and `file=<number of the list> <path>`. A number without a list means the default list.

`can_add` refuses an empty name, a line end, a used name (without upper and lower case), and the fixed names "Conflicts" and "Unversioned Files".

- [ ] Write unit tests in `lists.rs`: `a_new_change_goes_to_the_active_list`, `a_change_that_is_gone_is_forgotten`, `a_commit_removes_only_an_empty_list_that_is_not_active`, `a_removed_list_gives_its_files_to_the_default`, `names_are_different_without_upper_and_lower_case`. Extend the round trip in `tests/suite/notes.rs`, with a damaged number.
- [ ] Run them. Expected: they do not compile. Implement. Expected: they pass.
- [ ] Write unit tests in `commit_tab.rs`: with one list, `commit_rows` gives the same rows as before. With two lists, the order is "Conflicts", the active list with "(active)", the others, "Unversioned Files". After `activate`, only the files of the active list are checked. A move to another list clears the check. During a merge, there are no lists, and `update` does not run.
- [ ] The keys of groups and folders use a line end between the list and the folder, because a name can have `/`. Change `in_group`, `closed`, and `folder_menu` together.
- [ ] Write `changelists.ps1`: create "Login fix" from the menu of a file. Move a folder. Activate the list and commit: the commit has only its files. The list is still there, because it is active. Activate "Changes": "Login fix" is gone. Start a merge with a conflict, abort it, and look at the lists: they are the same. Start the app again: the lists are the same. Write a damaged line into the stored file: all changes are visible.
- [ ] Add the menus and the name window (`ask_name` is for Git commands, so use `dialog` with its error text). Key F2 is not in this release.
- [ ] Measure a refresh with 1,000 changed files in five lists against 0.6.0. Expected: at most 50 ms longer.
- [ ] Run `changelists`, `edit-commit`, `parts`, `merge`, `rebase`, `stash`, `daily-helpers`, and the suite. Expected: all pass.
- [ ] Commit: `feat: put changed files into changelists`.

### Task 5: Find a block again

**Files:** modify `src/lists.rs`, `src/notes.rs`. Create `tests/suite/lists.rs`.

**Interfaces, produces:**

```rust
// lists.rs
/// What the app remembers about a block. A range is the number of lines above the block, and at its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot { pub old: (usize, usize), pub new: (usize, usize), pub hash: u64, pub list: usize }
/// A file in more than one list. `base` is the ID of the committed file.
#[derive(Clone, Debug, PartialEq)]
pub struct Split { pub base: String, pub spots: Vec<Spot> }
#[derive(Debug, PartialEq)]
pub enum Place { List(usize), Joined, New }
pub fn place(before: &Split, base: &str, now: &[Block]) -> Vec<Place>;
pub fn hash(lines: &[u8]) -> u64;            // FNV-1a, because the hash of Rust can change with a new version
```

`committed_range` of `part.rs` moves to `Hunk::old_range`, with `Hunk::new_range` beside it. Both treat an empty range in the same way.

The lines in the stored file are `split=<base> <path>` and below it `block=<list> <old> <old end> <new> <new end> <hash>`.

- [ ] Write one unit test for each of these cases:
  - The same text is at the same committed line, or at the same line on the disk. Expected: `List`.
  - Equal blocks moved, and their number is the same. Expected: `List`, in their order.
  - A changed block is at the place of an old one. Expected: `List`. With another base, it is `New`.
  - Two blocks of one list become one. Expected: `List`.
  - Two blocks of two lists become one. Expected: `Joined`.
  - A block is at a new place. Expected: `New`.
- [ ] Write the suite test `a_block_stays_in_its_list` with real Git and a fixed random seed. 100 files with 3 to 12 blocks, some of them equal, and each in one of two lists. For each file, commit the blocks of one list. Expected: each other block is found in its own list. Then insert lines above and below the blocks, without touching them. Expected: the same.
- [ ] Run them. Expected: they do not compile. Implement the rules in the order of the design. A spot can match only one block. Expected: they pass.
- [ ] Commit: `feat: find a block in its list again after a change`.

### Task 6: Blocks in lists in the "Commit" tab

**Files:** modify `src/lists.rs`, `src/app/lists.rs`, `src/app/commit_tab.rs`, `src/app.rs`, `src/diff.rs`, `src/part.rs`, `ui/commit.slint`. Test: `tests/suite/lists.rs`, unit tests in `commit_tab.rs`.

**Interfaces, produces:**

```rust
// diff.rs. `load_status` uses it instead of the pair of path and blocks.
pub struct FileBlocks { pub path: String, pub base: String, pub blocks: Vec<Block> }
// lists.rs
impl Lists {
    pub fn move_blocks(&mut self, file: &FileBlocks, blocks: &[usize], name: &str);   // all blocks in one list: no `Split` anymore
    pub fn update_blocks(&mut self, file: &FileBlocks) -> bool;                        // true if blocks of two lists joined
    pub fn lists_of(&self, path: &str) -> Vec<usize>;
    pub fn block_list(&self, path: &str, block: usize) -> usize;
}
// part.rs
impl Choice { pub fn set_blocks(&mut self, blocks: impl Iterator<Item = usize>, checked: bool); }
```

`part_paths` also gives the files with a `Split`. The `Choice` of such a file is always in `parts`. A row of it has the key of the file, a line end, and the list.

- [ ] Write unit tests in `commit_tab.rs`: a file in two lists has two rows with "2 of 3 blocks" and "1 of 3 blocks". A click on one row changes only its blocks. A row with some checked blocks has a dash. If all blocks of both rows are checked, `active_parts` is empty, and the commit takes the complete file. A joined block is in the active list and is not checked. A deleted file with a `Split` goes to the active list and is not checked.
- [ ] Write the suite test `commits_the_blocks_of_one_list`: two equal blocks in two lists. The commit has the first one. After the refresh, the second one is in its list, and the file has one row. A second test changes the file after the choice: the commit fails, names the file, and HEAD is the same.
- [ ] Run them. Expected: they fail. Implement. `surprise` compares rows of both lists, because it compares the `Choice`.
- [ ] Run the suite, `edit`, `edit-commit`, `lines`, `parts`, `changelists`. Expected: all pass.
- [ ] Commit: `feat: commit the blocks of one changelist`.

### Task 7: Blocks in lists in the diff

**Files:** modify `src/editor.rs`, `src/app/view.rs`, `src/app/edit_view.rs`, `src/app/commit_tab.rs`, `src/part.rs`. Create `tests/window/cases/list-blocks.ps1`. Test: `tests/suite/part.rs`.

**Interfaces, produces:** `View::Worktree` gets `list: Option<String>`. `Editor::set_blocks(&mut self, units: &[Unit], others: &[Hunk])` draws `others` in gray. `part::revert(git, entry, blocks: &[Block])` takes back several blocks, the last one first.

`arrow_at` returns a position in the visible units now, so `revert_block` must use `unit.block`. Today, both numbers are the same.

- [ ] Write the suite test `reverts_only_the_chosen_blocks`: a file with mixed line ends and five blocks. Revert blocks 1, 3, and 5. The bytes of blocks 2 and 4, and of all other lines, are the same. If another program changes block 3 before the revert, the function returns an error and changes nothing.
- [ ] Write `list-blocks.ps1`: three blocks. Right-click block 2, and move it to a new list "Cleanup". The tab has two rows. The row of "Cleanup" shows one checkbox, and the row of "Changes" shows two. Edit block 2 in the app, and then in the file with another program: it stays in "Cleanup" both times. Commit "Changes": only blocks 1 and 3 are in the commit. Move the last block back: one row. In another file, edit the line between two blocks of two lists, so that they join: the message with the name of the list appears. "Revert..." on one row keeps the block of the other row.
- [ ] Run them. Expected: they fail. Implement. A click on the other row of the same file keeps an open edit, the caret, and Undo.
- [ ] Run `list-blocks`, `edit`, `edit-commit`, `edit-outside`, `lines`, `parts`, `revert-block`, `words`. Expected: all pass.
- [ ] Commit: `feat: move blocks of the diff to another changelist`.

### Task 8: Documents and final checks

**Files:** modify `README.md`, `CHANGELOG.md`, `PRIVACY.md`, `docs/roadmap.md`, `docs/manual-checklist.md`. Create `docs/images/changelists.png`.

- [ ] README: a section "Changelists", and short texts for the author and the stars. The picture shows only the example project.
- [ ] PRIVACY.md: name the second file, its place, and what it has. Say that it exists from version 0.7.0.
- [ ] Roadmap: a new heading "0.7.0", and the new open items "Single lines in different changelists" and "Drag and drop between changelists". CHANGELOG: under "Not released yet".
- [ ] Run the suite with Git 2.34.1, 2.53.0, and 2.56.1, and then all window tests.
- [ ] Measure the size of the program, and the memory with 60,000 commits and an open diff. Expected: below 20 MB and 60 MB.
- [ ] Commit: `docs: describe changelists, author, and favorites`.
- [ ] Independent review of the complete branch in a separate clone, with the review focus above. Fix findings that are critical or important, each with a test that fails first.
- [ ] Ponytail review of the complete branch, after the fixes of the independent review. Give the report to the owner.
