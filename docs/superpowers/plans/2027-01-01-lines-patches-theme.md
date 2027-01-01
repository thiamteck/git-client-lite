# History of lines, patch files, protected branches, and a light theme: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user sees the history of selected lines, creates and applies patch files, chooses the protected branches, and can use a light theme.

**Architecture:** Git does the work for lines and patches: `git log -L`, `git diff --cached` with a temporary index, `git show --format=email`, and `git apply`. The new file `patch.rs` has the patch commands. The protected branches are in `Notes`, and the theme is in `State`. Each Slint window has its own copy of `Theme`, so one function sets the theme in each new window.

**Tech stack:** Rust 1.100.1, Slint 1.19.1, Scintilla 5.6.7, the installed Git.

**Spec:** `docs/superpowers/specs/2027-01-01-lines-patches-theme-design.md`

## Global constraints

- Git 2.34 or newer. No new dependency. New features of `windows-sys` are fine.
- The program stays below 20 MB, and below 60 MB of private memory in the large test repository.
- "Dark" is the default. With it, each color is the same as in 0.7.0. Only the title bar can be different.
- No command for a patch changes the real index, except `git add --intent-to-add` after an apply. Do not use `git apply -N`: it damages the index in Git 2.34.1.
- An apply changes all files of the patch, or none.
- All texts follow the simple-english rules.
- Build and test: `export CARGO_TARGET_DIR="$USERPROFILE/.cargo-target/git-client-lite"`, then `mise exec -- cargo test -j 4`. Each task ends with `cargo clippy --all-targets --locked -- -D warnings` and `cargo fmt --check`.
- Window tests run only through `tests/window/run.ps1`, at most three at a time, and not beside the suite.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed.

## Review focus

1. A selection in a file with changes above, in, and below it. The history shows the commits of the correct lines. Task 4.
2. A patch of one row of a file in two lists, and a file that changes directly before the command. The patch has exactly the blocks of the row, or the app shows an error. Task 6.
3. A patch in which only the last file does not fit, and a patch with a new file that exists already. No file and no staged state changes. Task 7.
4. A stored file that the app cannot read. A force push and a drop stop with an error, and do not use the default list. Task 1.
5. A change of the theme while a menu, a diff with checkboxes, or an edit that is not saved is open. No text is lost, and no color of the old theme stays. Task 3.

---

### Task 1: Protected branches, without a window

**Files:** modify `src/notes.rs`, `src/push.rs`, `src/history.rs`, `src/app/sync.rs`. Test: `tests/suite/notes.rs`, `tests/suite/push.rs`, `tests/suite/history.rs`.

**Interfaces, produces:**

```rust
// notes.rs
pub struct Notes { /* as today */ pub protected: Option<String> }   // None: the user did not change it
pub const PROTECTED: &str = "main;master";
impl Notes { pub fn protected(&self) -> &str; }                     // the text, or `PROTECTED`
// push.rs
pub fn is_protected(name: &str, patterns: &str) -> bool;            // replaces `is_protected(name)`
pub struct Outgoing { /* as today */ pub protected: bool }          // `outgoing` fills it; replaces the method `is_protected`
```

The line in the file is `protected=main;release/*`. `parse` drops lines without a value today. `protected=` must stay, because an empty list means no protection.

- [ ] Write the unit test `protected_names` in `push.rs`. With `main; release/* ;*-live`: true for `main`, `MAIN`, `release/1/2`, `eu-live`. False for `main2`, `release`, `feature/main`. With `""` and with `;;`: false for `main` and for an empty name. With `a*b*c`: true for `abc` and `aXbYc`, false for `acb`.
- [ ] Write the suite tests. In `notes.rs`: the values `None`, `""`, and `main;发布/*` are the same after `format` and `parse`. In `push.rs`: with `protected=dev`, `outgoing` for `dev` is protected, and for `main` it is not. In `history.rs`: with `protected=dev`, a commit on `origin/dev` cannot be dropped, and a commit only on `origin/main` can.
- [ ] Write the suite test `a_broken_file_protects`: a folder has the name `git-client-lite.txt`. `outgoing` and the selection for a drop return an error.
- [ ] Run them. Expected: they do not compile. Implement. `outgoing` and the selection in `history.rs` call `notes::load` themselves, so that no caller can forget it. Compare with `to_lowercase`, and match `*` without a new crate.
- [ ] Run the suite. Expected: all pass. The existing tests for `main` and `master` change only from the method to the field.
- [ ] Commit: `feat: read the protected branches from the repository`.

### Task 2: The settings window

**Files:** create `src/app/settings.rs`, `ui/settings.slint`, `tests/window/cases/settings.ps1`. Modify `src/app.rs`, `ui/main.slint`.

**Interfaces, produces:** `App::settings(self: Rc<Self>)`. `SettingsWindow` is a `Modal` with `protected: string`, `protected-enabled: bool`, `repository: string`, and `done(bool)`. Task 3 adds `theme: int` to it.

- [ ] Write `settings.ps1`: open "Settings..." in the repository menu. The field has `main;master`. Enter `dev`, and press Escape: the stored file does not exist. Enter `dev` and press "OK": the file has `protected=dev`. In the push window of a diverged `dev`, "Force Push" is off. For a diverged `main`, it is on. Without an open repository, the field is off. "About Git Client Lite" and the recent folders still open the correct things.
- [ ] Run it with the program of 0.7.0. Expected: "not found: Settings...".
- [ ] Implement. The entry is after "Manage Remotes...". The `match` of the menu uses the text of each entry instead of fixed numbers, because Tasks 6 and 7 add more entries. Save with `change_notes`, and only if the text is different.
- [ ] Run `settings`, `push`, `diverged`, `recent`, `repositories`. Expected: all pass.
- [ ] Commit: `feat: change the protected branches in a settings window`.

### Task 3: The light theme

**Files:** create `src/theme.rs`. Modify `Cargo.toml` (feature `Win32_System_Registry`), `src/lib.rs`, `src/state.rs`, `src/win.rs`, `src/editor.rs`, `src/app.rs`, `src/app/settings.rs`, `ui/theme.slint`, `ui/log.slint`, `ui/settings.slint`, `ui/main.slint`. Create `tests/window/cases/theme.ps1`. Test: `tests/suite/state.rs`.

**Interfaces, produces:**

```rust
// state.rs
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Theme { #[default] Dark, Light, Windows }          // `theme=dark|light|windows`; any other text gives Dark
// theme.rs
pub struct Colors { /* one u32 for each color constant of editor.rs, the four marks, and the six tokens */ }
pub const DARK: Colors; pub const LIGHT: Colors;
pub fn is_light(theme: state::Theme) -> bool;               // `Windows` reads `AppsUseLightTheme`. Without this value: light, as Windows does.
// editor.rs
impl Editor { pub fn set_colors(&mut self, colors: &'static Colors); }   // does not touch text, caret, scroll position, or Undo
// win.rs
pub struct WindowEvents { /* as today */ pub settings_changed: Rc<dyn Fn()> }   // WM_SETTINGCHANGE
// app.rs
impl App { pub fn apply_theme(&self); }                     // the main window, an open menu, and the editor
```

In `ui/theme.slint`, `Theme` gets `in property <bool> light`, and each color is `light ? new : old`. `main.slint` exports `Theme` and `Palette`. The graph colors and the label backgrounds of `log.slint` move into `Theme`. The macro `modal!` also gives `fn set_light(&self, light: bool)`, which sets `Theme.light`, `Palette.color-scheme`, and the title bar with `set_theme` of winit. `modal`, `open_menu`, and the start of the app call it before the window is visible.

The settings store the theme as `remember_combine` stores its value. `read_shared` also reads the theme, so that a second window of the app does not write the old one when it closes.

- [ ] Write the suite test in `state.rs`: the three values are the same after `format` and `parse`, and `theme=blue` gives `Dark`.
- [ ] Write the unit test `light_text_is_readable` in `theme.rs`. It computes the contrast of WCAG. For `LIGHT`, the text and the six tokens have at least 4.5 on the background, on the four marks, and on the gray of another list. A second test reads `ui/theme.slint` as text, and does the same for `text`, `dim`, `error`, and all `kinds` on `background` and `editor`.
- [ ] Write the unit test `dark_did_not_change`: the values of `DARK` are the numbers of 0.7.0 in `editor.rs`.
- [ ] Write `theme.ps1`. Read single pixels from its pictures. Start: the background of the list is `#2b2d30`. Open a diff with checkboxes, scroll down, and type a letter. Choose "Light" in the settings. The list, the editor, and the margin are light. The letter is there, the caret and the first visible line are the same, and Ctrl+Z removes the letter. Open a menu, "About", and the commit options: each is light. Open a second window of the app before the change, and close it after the change. Restart: still light. Choose "Dark": the same pixels as at the start. Choose "Sync with Windows": the window has the color for the current value of Windows. The test does not change that value.
- [ ] Run them. Expected: they fail. Implement. Split the colors out of `prepare_pane` and `fill_pane` into one function, which `show` and `set_colors` both use. The light theme uses `Explorer` instead of `DarkMode_Explorer`.
- [ ] Send `WM_SETTINGCHANGE` to the window in `theme.ps1` while the choice is "Dark" and "Light". Expected: no change, and no error.
- [ ] Take one picture of each window in both themes, and look at all of them. Write each fixed problem into the ledger.
- [ ] Run `theme`, `settings`, `words`, `parts`, `annotate`, `merge`, `open-menu`, `filters`. Expected: all pass.
- [ ] Commit: `feat: add a light theme`.

### Task 4: The history of lines, without a window

**Files:** modify `src/log.rs`, `src/diff.rs`. Test: `tests/suite/log.rs`, `tests/suite/diff.rs`.

**Interfaces, produces:**

```rust
// log.rs
/// The third value is the first of the lines in the new file of that commit. A merge has no value.
pub fn line_history(git: &Git, start: &str, path: &str, lines: RangeInclusive<usize>)
    -> Result<Vec<(Commit, Change, Option<usize>)>, GitError>;
// diff.rs
/// Finds the committed lines for lines on the disk. Line numbers start at 1.
pub fn committed_lines(hunks: &[Hunk], lines: RangeInclusive<usize>) -> Option<RangeInclusive<usize>>;
```

`line_history` runs `git -c core.quotePath=false log --topo-order --decorate=full <DATE> <record_format()> -L<a>,<b>:<path> --no-color --no-ext-diff --no-textconv --src-prefix=a/ --dst-prefix=b/ <start>`. A record starts with `\x1e` at the start of the output or directly after a line end. A line of a diff always starts with another character. The paths come from the `---` and `+++` lines before the first `@@`. Newer versions of Git put a tab after a name with a space. `/dev/null` gives the status `A`. A record without a diff takes the old path of the record before it, or `path` for the first one.

- [ ] Write the unit test `lines_before_the_commit`. The file has 10 committed lines. Line 2 is deleted, lines 5 and 6 are one changed line, and two new lines are after line 8. On the disk: 1 gives 1, 2 gives 3, 4 gives 5 to 6, 3 to 5 gives 4 to 7, and the two new lines give nothing. The new lines together with the line after them give 9.
- [ ] Write a suite test that compares this with `git blame -s` for 200 random edits of a file. For each line that blame calls committed, the line number is the same.
- [ ] Write the suite test `follows_lines`. It has a file `a 文.txt` with an edit of line 10, a new line above it, a rename, an edit in two branches, and a merge with a conflict. One more commit changes line 20 only. The history of the line has each commit except the last one. It has the correct old and new path, and the correct first line. The content of one version has the byte `\x1e` in the line. A start at the parent of the rename works with the old name.
- [ ] Write the suite test for the settings `diff.noprefix`, `color.ui=always`, `log.showSignature`, and `diff.external`: the result is the same.
- [ ] Run them. Expected: they do not compile. Implement. Run the suite. Expected: all pass, with Git 2.34.1 and 2.56.1 too.
- [ ] Commit: `feat: find the commits that changed some lines`.

### Task 5: The history of lines in the app

**Files:** modify `src/app/edit_view.rs`, `src/app/view.rs`, `src/app/log_panel.rs`, `src/editor.rs`, `src/diff.rs`. Create `tests/window/cases/line-history.ps1`.

**Interfaces, consumes:** `line_history`, `committed_lines`. **Produces:** `log.history` becomes `Option<History>` with `struct History { start: String, path: String, lines: Option<RangeInclusive<usize>> }`. `App::show_line_history(self: Rc<Self>, pane: usize, lines: RangeInclusive<usize>)`. `Editor::go_to_line(&self, pane: usize, line: usize)`, for a line of the file.

| View | Start | Path | Lines |
|---|---|---|---|
| File on disk, or the right side of its diff | `HEAD` | `committed_path()` | through `committed_lines` |
| Left side of that diff | `HEAD` | `committed_path()` | as selected |
| File or right side of a commit | the commit | `change.path` | as selected |
| Left side of a commit | its parent | `change.old_path` | as selected |

- [ ] Write `line-history.ps1`. Select two committed lines in a file without changes. The title is "History of Order.java:14-15", and the list has exactly the commits of these lines. A click on a commit opens its diff, and the line is visible in a file with 300 lines. Type a new line above, do not save, and use the menu again: the title still has 14-15. On the new line, the message "These lines are not committed yet." appears, and the log stays. The left side of a diff works. In the view of an old commit, the title has the hash. In the view of a conflict, the entry does not exist. For a new file, it is off. "Show History" for the file still works, and the "x" closes each history.
- [ ] Run it. Expected: "not found: Show History for Selection".
- [ ] Implement. Call `settle_edit` first, and load the hunks with `file_blocks` after it. Limit the last line to the number of lines that Git counts. The entry is off if `has_git_lines` is false.
- [ ] Run `line-history`, `file-history`, `filters`, `lines`, `merge`, `old-commit`, `annotate`. Expected: all pass.
- [ ] Measure three lines in the repository with 60,000 commits. Expected: below 2 seconds.
- [ ] Commit: `feat: show the history of selected lines`.

### Task 6: Create patches

**Files:** create `src/patch.rs`, `src/app/patches.rs`, `tests/suite/patch.rs`, `tests/window/cases/create-patch.ps1`. Modify `src/lib.rs`, `src/commit.rs`, `src/app.rs`, `src/app/commit_tab.rs`, `src/app/ref_actions.rs`, `src/editor.rs`, `tests/suite/main.rs`.

**Interfaces, produces:**

```rust
// patch.rs
pub fn of_changes(git: &Git, entries: &[Entry], parts: &HashMap<String, Choice>) -> Result<Vec<u8>, GitError>;
pub fn of_commit(git: &Git, hash: &str) -> Result<Vec<u8>, GitError>;
pub fn file_name(text: &str) -> String;      // "Login fix" gives "Login fix.patch"
// commit.rs, out of `commit_with_temporary_index`. It gives `run` the temporary index with the changes, and removes it after.
pub(crate) fn with_changes<T>(git, entries, parts, run: impl FnOnce(&Git) -> Result<T, GitError>) -> Result<T, GitError>;
// editor.rs
impl Editor { pub fn copy_text(&self, text: &str); }       // SCI_COPYTEXT
```

`of_changes` runs `diff --cached --binary --full-index -M --no-color --no-ext-diff --no-textconv --src-prefix=a/ --dst-prefix=b/ HEAD`. `of_commit` runs `show --format=email --no-show-signature` with the same options, without `--cached` and `HEAD`. The temporary index gets its own name, so that a patch and a commit cannot use the same file.

- [ ] Write the suite test `a_patch_makes_the_same_files`. The changes are an edit with Windows line ends, a file without a last line end, a new file, a deleted file, a renamed and edited file, a binary file, and a name with Chinese letters. Apply the patch with Git in a clone: each file has the same bytes. In the first repository, the bytes of the index file and the output of `git status` did not change.
- [ ] Write the suite test `a_patch_has_only_the_chosen_blocks`: two equal blocks, and the choice has the second one. If the file changes after the choice, the function returns an error with the name of the file.
- [ ] Write the suite test `a_patch_of_a_commit`: `git am` in a clone gives the same tree, author, and message. It works for the first commit of a repository, and with `diff.noprefix`, `color.ui=always`, `format.pretty=oneline`, and `log.showSignature`.
- [ ] Write the unit test for `file_name`: `a/b: c?` gives `a b c.patch`. An empty text, `...`, and `CON` give a name that Windows accepts. A long text has at most 60 characters before the end.
- [ ] Run them. Expected: they do not compile. Implement. The existing tests for commits do not change.
- [ ] Write `create-patch.ps1`. "Copy as Patch to Clipboard" for a file, for a folder, for one row of a file in two lists, for a commit, and for the checked changes. Each time, `git apply --check` accepts the text of the clipboard in a clean clone, and the files in it are correct. Check that a merge commit and a conflict have the entry off. "Create Patch..." opens the dialog of Windows, and the saved file has the same bytes. A file with a GBK text gives the message about the clipboard, and "Create Patch..." works for it. Keep the text that was in the clipboard before the test, and put it back.
- [ ] Run it. Expected: "not found: Create Patch...". Implement with `rfd` and `save_file`. Save an open edit first.
- [ ] Run `create-patch`, `changelists`, `list-blocks`, `operations`, `pick`, `settings`. Expected: all pass.
- [ ] Commit: `feat: create patch files`.

### Task 7: Apply patches

**Files:** modify `Cargo.toml` (features `Win32_System_DataExchange` and `Win32_System_Memory`), `src/patch.rs`, `src/win.rs`, `src/app/patches.rs`, `src/app.rs`, `tests/suite/patch.rs`. Create `tests/window/cases/apply-patch.ps1`.

**Interfaces, produces:** `patch::apply(git: &Git, patch: Vec<u8>) -> Result<(), GitError>`. `win::clipboard_text() -> Option<String>`.

`apply` changes the line ends back if the first line ends with `\r\n`. Then it runs `apply --whitespace=nowarn -`. Then it reads the names with `apply --numstat -z -`, finds the ones that `ls-files --others -z` gives, and runs `add --intent-to-add --force` for them.

- [ ] Write the suite test `applies_all_or_nothing`. A patch for three files does not fit in the last one. The function returns the text of Git with the name of this file. The files, the index, and `git status` are the same as before. The same is true for a new file that exists already, for the path `../evil.txt`, and for `.git/config`.
- [ ] Write the suite test `new_files_are_changes`: after a patch with a new, a renamed, and an ignored new file, `status` has the kinds `Added`, `Renamed`, and `Added`, and no `Unversioned`. A commit with the app has all three.
- [ ] Write the suite test `line_ends_of_the_clipboard`: a patch with `\r\n` in all lines works, for a file with `\n` and for a file with `\r\n`. A patch with `\r\n` only in the content also works.
- [ ] Run them. Expected: they do not compile. Implement. Run the suite. Expected: all pass, with Git 2.34.1 and 2.56.1 too.
- [ ] Write `apply-patch.ps1`. Make a second list active. Apply from the clipboard: the changed file and the new file are in this list and checked. Apply it again: the message of Git appears, and nothing changes. An empty clipboard, and one with a picture, give "The clipboard has no patch." An open edit in another file is saved and not lost. An open edit in the same file is in the file after the patch, or the patch fails and the edit stays. "Apply Patch..." with a file works.
- [ ] Run it. Expected: "not found: Apply Patch...". Implement with `write`, after `settle_edit`.
- [ ] Run `apply-patch`, `create-patch`, `edit-outside`, `changelists`, `settings`. Expected: all pass.
- [ ] Commit: `feat: apply patch files`.

### Task 8: Documents and final checks

**Files:** modify `README.md`, `CHANGELOG.md`, `PRIVACY.md`, `docs/guide.md`, `docs/roadmap.md`, `docs/manual-checklist.md`. Create `docs/images/light.png`.

- [ ] Guide: short sections for the four features, each at the place that fits how often a user needs it. README: one line for each in the list of features, and no new picture. The picture of the light theme is in the guide, and shows only the example project.
- [ ] PRIVACY.md: name the protected branches and the theme. Say that a patch of a commit has the name and email address of its author.
- [ ] Roadmap: mark the four items. CHANGELOG: under "Not released yet".
- [ ] Manual checklist: change the Windows choice for light and dark while the app is open with "Sync with Windows". The automatic test cannot do this without a change of the user's computer.
- [ ] Run the suite with Git 2.34.1, 2.53.0, and 2.56.1, and then all window tests.
- [ ] Measure the size of the program, and the memory with 60,000 commits and an open diff. Expected: below 20 MB and 60 MB.
- [ ] Commit: `docs: describe the features of 0.8.0`.
- [ ] Independent review of the complete branch in a separate clone, with the review focus above. Fix findings that are critical or important, each with a test that fails first.
- [ ] Ponytail review of the complete branch, after the fixes of the independent review. Give the report to the owner.
