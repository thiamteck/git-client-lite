# Release 0.3.0 Find Things Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Filter the log, show the history of one file, and show who changed each line. Also tell the user that a merge has nothing to do.

**Architecture:** The Git logic is in plain functions without a window: a filter and a file history in `src/log.rs`, and a new module `src/blame.rs`. The log panel keeps one list and changes only its source. The annotations use the margin that the merge buttons already have.

**Tech Stack:** Rust 1.100.1 (through mise), Slint 1.19.1, Scintilla 5.6.7. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-30-find-things-design.md`

## Decisions of this plan

The spec leaves these points open, or this plan changes them. Task 7 writes them into the spec.

1. Before a merge, the app asks Git whether the branch is already in `HEAD`. `branches::merge` stays as it is.
2. The editor gets no new event. `EditorEvent::Button` means a block button in a merge, and an annotation in all other views.
3. "Show History" and "Annotate" are also off for an added file, because it has no commit yet.
4. A refresh reads the annotations again, also for the same text, because a commit changes them.

## Global Constraints

- Windows only. The app needs Git 2.34 or later.
- `unsafe` code lives only in `src/editor.rs` and `src/win.rs`.
- Every `git` call goes through `Git`. Reads run through `App::read`, so they never block the window.
- Nothing in this release changes the repository.
- The program is at most 20 MB. With a normal repository open, private memory is at most 60 MB.
- "In a history of 60,000 commits, the result of a filter appears in at most 2 seconds after the last key."
- Run every command as `mise exec -- cargo ...`. Before each commit, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass.
- Window tests run on an invisible desktop, never on the screen of the user.
- End each commit message with the attribution line that the session gives.
- Do not push.

## Facts from the tests

- `git log --follow` with `--skip` or with `--grep` loses the commits before a rename.
- With `-z --name-status` and a format that starts with `%x1e`, a record is `\x1e<fields>\0\nM\0<path>\0`. A rename is `R100\0<old>\0<new>\0`.
- With `--follow`, Git leaves out every merge commit. With `-c`, it lists them. If the file is different from all parents, the merge has a status with one letter for each parent, such as `MM`. With `--combined-all-paths`, the names in all parents and the new name follow. All other merges have no path.
- A backslash does not escape `[` in a path pattern on Windows. `[[]` works.
- `:(icase)` needs a call without `--literal-pathspecs`.
- `git blame --porcelain` gives the author and the time only for the first line of each commit.

## Review Focus

1. Special characters in a filter, such as `[id].tsx`, `*`, `--all`, or a quotation mark, are plain text. Tests are in Task 1.
2. A slow older result never replaces a newer one: typing during a search, a click on another file while Annotate runs, and a change of the repository. The window test is in Task 7.
3. A file history across renames opens each diff with the names of that time, also at the rename itself. Tests are in Tasks 2 and 5.
4. A refresh keeps the filters, the file history, the selected commit, and the scroll position. The window test is in Task 7.
5. A click on an annotation works for a commit that is not in the list, for example because of a filter. The window test is in Task 7.

## Files

| File | Change |
|---|---|
| `src/git.rs` | A call for path patterns |
| `src/log.rs` | `Filter`, a filter in `load`, and `history` |
| `src/blame.rs` (new), `src/lib.rs` | The commit of each line |
| `src/branches.rs`, `src/app/branch_menu.rs` | The message for a merge that has nothing to do |
| `src/app/log_panel.rs` | The source of the list, the filters, and the file history |
| `src/app/view.rs`, `src/app.rs` | Load, show, and click annotations |
| `src/app/commit_tab.rs`, `src/app/files_tab.rs` | The two menu entries |
| `src/editor.rs` | Annotations in the margin |
| `ui/log.slint`, `ui/files.slint`, `ui/main.slint` | Filter row, history label, menu in the Files tab, and the Annotate button |
| `tests/suite/{log,branches}.rs`, `tests/suite/blame.rs` (new) | Tests |

---

### Task 1: Filters in the log data

**Files:** Modify `src/git.rs`, `src/log.rs`, `src/app/log_panel.rs` (only the two calls of `load`). Test: `tests/suite/log.rs`.

**Interfaces:**
- Produces: `Git::run_patterns(&self, args: &[&str]) -> Result<Vec<u8>, GitError>`. It is `run` without `--literal-pathspecs`.
- Produces: `#[derive(Clone, Debug, Default, PartialEq)] pub struct Filter { pub text: String, pub author: String, pub path: String, pub days: u32 }`. Zero days means any date.
- Produces: `Filter::is_empty(&self) -> bool`.
- Changes: `log::load(git: &Git, scope: &Scope, filter: &Filter, skip: usize) -> Result<Vec<Commit>, GitError>`.

- [ ] **Step 1: Write the failing tests**

Give all existing calls of `load` in this file the argument `&Filter::default()`.

```rust
/// Bob: "other" in b.txt, 40 days ago, and "Fix login" in src/i.tsx. Ann: "Add [login] page" in src/App/[id].tsx.
fn searchable() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("b.txt", "x\n");
    repo.sh(&["add", "-A"]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let old = repo.git.with_env("GIT_COMMITTER_DATE", Path::new(&format!("@{} +0000", now - 40 * 86400)));
    old.run(&["commit", "-q", "--author", "Bob Ray <bob@example.invalid>", "-m", "other"]).unwrap();
    for (path, author, message) in [
        ("src/App/[id].tsx", "Ann Lee <ann@example.invalid>", "Add [login] page\n\nSecond paragraph"),
        ("src/i.tsx", "Bob Ray <bob@example.invalid>", "Fix login"),
    ] {
        repo.write(path, "x\n");
        repo.sh(&["add", "-A"]);
        repo.sh(&["commit", "-q", "--author", author, "-m", message]);
    }
    repo
}

fn found(repo: &TestRepo, filter: Filter) -> Vec<String> {
    let commits = load(&repo.git, &Scope::All, &filter, 0).unwrap();
    subjects(&commits).into_iter().map(String::from).collect()
}

#[test]
fn filters_by_text() {
    let repo = searchable();
    let text = |text: &str| found(&repo, Filter { text: text.into(), ..Filter::default() });
    assert_eq!(text("LOGIN"), ["Add [login] page", "Fix login"]);
    assert_eq!(text("[login]"), ["Add [login] page"]);
    assert_eq!(text("second para"), ["Add [login] page"]);
    assert_eq!(text("--all"), [""; 0]);
    assert_eq!(text("lo.in"), [""; 0]);
}

#[test]
fn filters_by_author() {
    let repo = searchable();
    let author = |text: &str| found(&repo, Filter { author: text.into(), ..Filter::default() });
    assert_eq!(author("ann"), ["Add [login] page"]);
    assert_eq!(author("BOB@example"), ["Fix login", "other"]);
}

#[test]
fn filters_by_path() {
    let repo = searchable();
    let path = |text: &str| found(&repo, Filter { path: text.into(), ..Filter::default() });
    assert_eq!(path("[ID].tsx"), ["Add [login] page"]);
    assert_eq!(path("src\\app"), ["Add [login] page"]);
    assert_eq!(path("src"), ["Add [login] page", "Fix login"]);
    assert_eq!(path("*"), [""; 0]);
    assert_eq!(path("?"), [""; 0]);
}

#[test]
fn filters_by_date() {
    let repo = searchable();
    let days = |days| found(&repo, Filter { days, ..Filter::default() });
    assert_eq!(days(30), ["Add [login] page", "Fix login"]);
    assert_eq!(days(365), ["Add [login] page", "Fix login", "other"]);
}

#[test]
fn a_commit_must_match_all_filters() {
    let repo = searchable();
    let filter = Filter { text: "login".into(), author: "bob".into(), path: "src".into(), days: 30 };
    assert_eq!(found(&repo, filter.clone()), ["Fix login"]);
    assert_eq!(found(&repo, Filter { author: "ann".into(), path: "i.tsx".into(), ..filter }), [""; 0]);
}

#[test]
fn finds_a_hash_on_another_branch() {
    let repo = two_branches();
    let hash = repo.sh(&["rev-parse", "side"]);
    let main = Scope::Ref("refs/heads/main".into());
    for text in [&hash[..7], &hash.to_uppercase()] {
        let filter = Filter { text: text.into(), author: "nobody".into(), ..Filter::default() };
        assert_eq!(subjects(&load(&repo.git, &main, &filter, 0).unwrap()), ["side"]);
    }
}

#[test]
fn a_branch_name_is_not_a_hash() {
    let repo = two_branches();
    repo.sh(&["branch", "facade1", "side"]);
    assert_eq!(found(&repo, Filter { text: "facade1".into(), ..Filter::default() }), [""; 0]);
}
```

- [ ] **Step 2: Run the tests.** Run: `mise exec -- cargo test --test suite log::` Expected: a compile error, because `Filter` does not exist.

- [ ] **Step 3: Implement `run_patterns` in `src/git.rs`.** `execute` gets a parameter that turns `--literal-pathspecs` off.

- [ ] **Step 4: Implement `Filter` and the new `load` in `src/log.rs`.**
  - Trim each text. Ignore a filter that is empty after that.
  - Options: `--regexp-ignore-case`, `--fixed-strings`, `--grep=<text>`, `--author=<text>`, `--since=<days>.days`.
  - Path: replace `\` with `/`, and then `[`, `*`, `?` with `[[]`, `[*]`, `[?]`. The path spec is `:(icase)*<path>*` after `--`. Use `run_patterns` only with a path filter.
  - Hash: the text has 7 to 40 hexadecimal digits, `git rev-parse --verify --quiet <text>^{commit}` succeeds, and the result starts with the text in lower case. Then return only this commit, with the same format and `-n1`.

- [ ] **Step 5: Run the tests.** Run: `mise exec -- cargo test --test suite log::` Expected: PASS

- [ ] **Step 6: Commit** with the message `feat: filter the log`

---

### Task 2: History of a file

**Files:** Modify `src/log.rs`. Test: `tests/suite/log.rs`.

**Interfaces:**
- Consumes: `Commit`, `Change`, and the private `parse`.
- Produces: `log::history(git: &Git, start: &str, path: &str) -> Result<Vec<(Commit, Change)>, GitError>`. `Change` has the names of the file in that commit.

- [ ] **Step 1: Write the failing tests**

```rust
/// "one" adds a, "two" renames a to b, "three" changes b, "four" renames b to c, "five" deletes c.
fn renamed_twice() -> TestRepo {
    let repo = TestRepo::new();
    let text = |last: &str| format!("1\n2\n3\n4\n5\n6\n7\n8\n{last}\n");
    repo.write("a [x]", &text("one"));
    repo.commit_all("one");
    repo.sh(&["mv", "a [x]", "b"]);
    repo.commit_all("two");
    repo.write("b", &text("three"));
    repo.write("other", "x");
    repo.commit_all("three");
    repo.sh(&["mv", "b", "c"]);
    repo.commit_all("four");
    repo.sh(&["rm", "-q", "c"]);
    repo.commit_all("five");
    repo
}

fn rows(history: &[(Commit, Change)]) -> Vec<(&str, Change)> {
    history.iter().map(|(commit, change)| (commit.subject.as_str(), change.clone())).collect()
}

#[test]
fn history_follows_renames() {
    let repo = renamed_twice();
    let old = [("two", change('R', "a [x]", "b")), ("one", change('A', "a [x]", "a [x]"))];
    let middle = [("four", change('R', "b", "c")), ("three", change('M', "b", "b"))];
    let all = [&[("five", change('D', "c", "c"))][..], &middle, &old].concat();
    assert_eq!(rows(&history(&repo.git, "HEAD", "c").unwrap()), all);
    assert_eq!(rows(&history(&repo.git, "HEAD~1", "c").unwrap()), all[1..]);
    assert_eq!(rows(&history(&repo.git, "HEAD~3", "b").unwrap()), old);
}

#[test]
fn a_history_has_only_merges_that_changed_the_file() {
    let line = |text: &str| format!("1\n2\n3\n4\n5\n6\n7\n8\n{text}\n");
    let repo = TestRepo::merge_of(&[("a", &line("base"))], &[("a", &line("main"))], &[("a", &line("side"))]);
    repo.write("a", &line("both"));
    repo.commit_all("merge");
    repo.sh(&["switch", "-q", "-c", "clean", "HEAD~1"]);
    repo.write("other", "x");
    repo.commit_all("other");
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["merge", "-q", "-m", "clean merge", "clean"]);
    repo.sh(&["mv", "a", "b"]);
    repo.commit_all("rename");
    let history = history(&repo.git, "HEAD", "b").unwrap();
    assert_eq!(rows(&history)[1], ("merge", change('M', "a", "a")));
    assert_eq!(history[1].0.parents.len(), 2);
}
```

- [ ] **Step 2: Run the tests.** Run: `mise exec -- cargo test --test suite history` Expected: a compile error, because `history` does not exist.

- [ ] **Step 3: Implement `history` in `src/log.rs`.** Command: `log -z --topo-order --follow -c --combined-all-paths --name-status --decorate=full <DATE> <format> <start> -- <path>`. The format is that of `load` with `%x1e` in front. Split the output at `\x1e`. Skip a commit without a path. The first letter is the status. The first path is the old name, and the last path is the new name. Share the format text with `load`.

- [ ] **Step 4: Run the tests.** Run: `mise exec -- cargo test --test suite log::` Expected: PASS

- [ ] **Step 5: Commit** with the message `feat: load the history of a file`

---

### Task 3: Commit of each line, and the merge message

**Files:** Create `src/blame.rs`, `tests/suite/blame.rs`. Modify `src/lib.rs`, `src/branches.rs`, `src/app/branch_menu.rs`, `tests/suite/main.rs`. Test: `tests/suite/blame.rs`, `tests/suite/branches.rs`.

**Interfaces:**
- Produces: `#[derive(Clone, Debug, PartialEq)] pub struct Line { pub commit: Option<String>, pub author: String, pub date: String }` in `src/blame.rs`. `commit` is `None` for a line that is not committed. `date` is `YYYY-MM-DD` in the time zone of the author.
- Produces: `blame::load(git: &Git, commit: Option<&str>, path: &str) -> Result<Vec<Line>, GitError>`. Without a commit, it reads the file on disk.
- Produces: `Line::label(&self) -> String`: the date, a space, and the author cut after 20 characters, or `Not committed`.
- Produces: `branches::is_merged(git: &Git, branch: &Branch) -> bool`

- [ ] **Step 1: Write the failing tests**

```rust
// tests/suite/blame.rs
fn commit(repo: &TestRepo, author: &str, date: &str) -> String {
    repo.sh(&["add", "-A"]);
    repo.sh(&["commit", "-q", "--author", &format!("{author} <x@example.invalid>"), "--date", date, "-m", "x"]);
    repo.sh(&["rev-parse", "HEAD"])
}

fn labels(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::label).collect()
}

#[test]
fn each_line_has_its_commit() {
    let repo = TestRepo::new();
    repo.write("a 文", "1\n2\n3\n4\n5\n");
    let first = commit(&repo, "Ann", "2024-02-29T23:30:00 -0800");
    repo.write("a 文", "1\nTWO\n3\n4\n5\n");
    let second = commit(&repo, "A very long name 文文文文文", "2025-01-01T00:10:00 +0800");
    repo.sh(&["mv", "a 文", "b"]);
    repo.write("b", "1\nTWO\n3\nlocal\n5");
    let lines = load(&repo.git, None, "b").unwrap();
    let (ann, long) = ("2024-02-29 Ann", "2025-01-01 A very long name 文文文");
    assert_eq!(labels(&lines), [ann, long, ann, "Not committed", "Not committed"]);
    let commits: Vec<_> = lines.iter().map(|line| line.commit.clone()).collect();
    assert_eq!(commits, [Some(first.clone()), Some(second.clone()), Some(first.clone()), None, None]);
    assert_eq!(labels(&load(&repo.git, Some(&first), "a 文").unwrap()), [ann; 5]);
}

#[test]
fn special_files() {
    let repo = TestRepo::new();
    repo.write("empty", "");
    std::fs::write(repo.git.root().join("wide"), b"\xFF\xFEa\0\n\0b\0\n\0").unwrap();
    commit(&repo, "Ann", "2024-12-31T12:00:00 +0000");
    assert_eq!(load(&repo.git, None, "empty").unwrap(), []);
    assert_eq!(load(&repo.git, None, "wide").unwrap()[0].label(), "2024-12-31 Ann");
    repo.write("new", "x\n");
    assert!(load(&repo.git, None, "new").unwrap_err().output.contains("no such path"));
}

// src/blame.rs
#[test]
fn dates() {
    assert_eq!([-1, 0, 951_782_400].map(date), ["1969-12-31", "1970-01-01", "2000-02-29"]);
}

// tests/suite/branches.rs
#[test]
fn knows_a_merged_branch() {
    let repo = two_branches();
    let side = branch("side", None, false);
    assert!(!is_merged(&repo.git, &side));
    merge(&repo.git, &side).unwrap();
    assert!(is_merged(&repo.git, &side));
}
```

- [ ] **Step 2: Run the tests.** Run: `mise exec -- cargo test --test suite` Expected: a compile error, because `blame` and `is_merged` do not exist.

- [ ] **Step 3: Implement `src/blame.rs`.** Command: `blame --porcelain [<commit>] -- <path>`. A header is a hash of 40 or 64 digits and two or three numbers. Lines with `author ` and `author-time ` and `author-tz ` follow only for a new commit, so keep them in a map. A line that starts with a tab ends the entry. A hash of zeros is not committed. The Rust standard library has no calendar, so use this for the date, with `seconds` in the time zone of the author:

```rust
/// Turns seconds since 1970 into a date. See "days_from_civil" by Howard Hinnant.
fn date(seconds: i64) -> String {
    let days = seconds.div_euclid(86400) + 719468;
    let (era, day_of_era) = (days.div_euclid(146097), days.rem_euclid(146097));
    let year = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}")
}
```

- [ ] **Step 4: Implement `is_merged`** with `git merge-base --is-ancestor <full ref> HEAD`. In `merge_menu`, read it before `App::write`. If it is true, show a dialog with the heading `Nothing to merge` and the text `<current> already contains all commits of <branch>.`, and do not merge. For a remote branch, `<branch>` is `origin/name`.

- [ ] **Step 5: Run the tests.** Run: `mise exec -- cargo test` Expected: PASS

- [ ] **Step 6: Commit** with the message `feat: find the commit of each line, and explain a merge with nothing to do`

---

### Task 4: Filter row in the window

**Files:** Modify `src/app/log_panel.rs`, `src/app.rs`, `ui/log.slint`, `ui/main.slint`.

**Interfaces:**
- Consumes: `Filter`, `log::load`.
- Produces: `enum Source { Log(Scope, Filter), History { start: String, path: String } }` in `log_panel.rs`, with `Clone` and `PartialEq`. `LogPanel::loaded` becomes `Option<(Source, String)>`. Task 4 builds only `Source::Log`.
- Produces: `LogModel::replace(&self, commits: Vec<Commit>, graph: bool)`. Without a graph, each row has width 0 and no lines, also for later pages.
- Produces these properties of `Main`: `in-out property <string>` for `filter-text`, `filter-author`, and `filter-path`, `in-out property <int> filter-days`, and `in property <string> log-notice`.
- Produces these callbacks of `Main`: `filter-changed(bool)`, with true for a search at once, and `date-menu(length, length)`.

- [ ] **Step 1: Add the component `LogFilter` to `ui/log.slint`.** It is in the row of "Hide Log". It has three `LineEdit` fields, a button with an arrow for the date, and `Clear`. The placeholders and accessible labels of the fields are `Search text or hash`, `Filter by author`, and `Filter by path`. `Clear` is visible only with an active filter. Each field is in a `FocusScope` with `capture-key-pressed`, as the find box in `ui/main.slint`: Enter calls `filter-changed(true)`. Escape in a field with text empties it and calls `filter-changed(true)`. A closed log hides the row.

- [ ] **Step 2: Connect the filters in `log_panel.rs`.**
  - `filter-changed(false)` starts a timer of 300 ms, and `filter-changed(true)` runs at once. Both end in `refresh_log`.
  - `refresh_log` builds the `Source` from the scope and the fields, and `load_more` uses the source that is loaded.
  - The date menu uses `App::menu` with `Any date`, `Last 7 days`, `Last 30 days`, and `Last 365 days`, because it can cover the editor.
  - If a filter is active and the list is empty, `log-notice` is `No commits match.` Otherwise it is empty.
  - After a change of the source, the list scrolls to the top. If the selected commit is in the new list, the list scrolls to it.
  - `clear_log` empties the filters.

- [ ] **Step 3: Test the row by hand on an invisible desktop.** Expected: typing filters after a pause, and Enter filters at once. Escape and `Clear` restore the complete log with its graph. A click on a branch keeps the filters.

- [ ] **Step 4: Run all tests and clippy.** Expected: PASS

- [ ] **Step 5: Commit** with the message `feat: add filters to the log panel`

---

### Task 5: File history in the window

**Files:** Modify `src/app/log_panel.rs`, `src/app/commit_tab.rs`, `src/app/files_tab.rs`, `ui/files.slint`, `ui/log.slint`, `ui/main.slint`. Test: unit test in `src/app/commit_tab.rs`.

**Interfaces:**
- Consumes: `log::history`, `Source::History`, `View::Commit`.
- Produces: `App::show_history(self: &Rc<Self>, start: Option<String>, path: String)`. `None` means `HEAD`.
- Produces: `pub const HISTORY: &str = "Show History"` and `pub const ANNOTATE: &str = "Annotate"` in `commit_tab.rs`.
- Produces: `pub fn commands(kind: Option<&Kind>, in_merge: bool) -> Vec<(&'static str, bool)>` in `commit_tab.rs`. It returns the menu entries of a file and whether each one is on. `None` is a file without changes.
- Produces in `Main`: `in property <string> history-title`, `callback close-history()`, and `callback file-menu(int, length, length)`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn menu_of_each_kind() {
    let menu = |kind: Option<Kind>, merge| commands(kind.as_ref(), merge);
    let both = |on| [(HISTORY, on), (ANNOTATE, on)];
    assert_eq!(menu(None, false), both(true));
    assert_eq!(menu(Some(Kind::Unversioned), false), both(false));
    assert_eq!(menu(Some(Kind::Modified), false), [&[("Revert...", true)][..], &both(true)].concat());
    assert_eq!(menu(Some(Kind::Added), false), [&[("Revert...", true)][..], &both(false)].concat());
    let off = [(HISTORY, true), (ANNOTATE, false)];
    assert_eq!(menu(Some(Kind::Deleted), false), [&[("Revert...", true)][..], &off].concat());
    let solve = [("Mark as Resolved", true), ("Accept Yours", true), ("Accept Theirs", true)];
    assert_eq!(menu(Some(Kind::Conflicted), true), [&solve[..], &off].concat());
    assert_eq!(menu(Some(Kind::Conflicted), false), [&solve[..1], &off].concat());
}
```

- [ ] **Step 2: Run it.** Run: `mise exec -- cargo test --lib menu_of_each_kind` Expected: a compile error, because `commands` does not exist.

- [ ] **Step 3: Implement `commands`, and use it in the menus.**
  - The menu of the Commit tab picks by the text of the entry, not by its position. The entries that change the repository stay off while a command runs. The other two do not depend on it.
  - The Files tab gets the callback `context` of `FileList`. It has only `Show History` and `Annotate`, with the state that `commands` returns for the file.
  - The menu of a changed file in a commit has `Show File at This Commit`, `Show History`, and `Annotate`. For a deleted file, only the history is on.
  - `Annotate` does nothing until Task 6 connects it. Do not release between these tasks.

- [ ] **Step 4: Implement `show_history` and the label.**
  - For an uncommitted rename, the path is `from`.
  - `refresh_log` loads `Source::History` with `log::history`. `LogPanel` keeps one `Change` for each row. `load_more` does nothing for this source.
  - `history-title` is `History of <path>`, and for a start at a commit `History of <path> at <8 digits>`. With a title, the row shows it in place of the filters, with a button `x` that has the description `Close History`.
  - `close-history` and a click on a branch go back to `Source::Log` with the same filters. The scope refresh in `refresh_branches` must not close the history.
  - A selection in the history loads the details, and also opens `View::Commit` with the first parent and the `Change` of that row.
  - `show_history` opens a closed log, and `clear_log` closes the history.

- [ ] **Step 5: Test by hand on an invisible desktop** with a repository that has two renames. Expected: the rows are the commits of the file, and each click shows the diff with the names of that time.

- [ ] **Step 6: Run all tests and clippy.** Expected: PASS

- [ ] **Step 7: Commit** with the message `feat: show the history of a file`

---

### Task 6: Annotate in the window

**Files:** Modify `src/editor.rs`, `src/app.rs`, `src/app/view.rs`, `src/app/log_panel.rs`, `src/app/commit_tab.rs`, `src/app/files_tab.rs`, `ui/log.slint`, `ui/main.slint`.

**Interfaces:**
- Consumes: `blame::load`, `Line::label`, `commands`.
- Produces: `Editor::annotate(&self, labels: &[String]) -> bool`. An empty list removes the annotations. The number of labels must be the number of lines, or one less. Otherwise it removes the annotations and returns false.
- Produces: `App::show_commit(self: &Rc<Self>, hash: &str)`.
- Produces in `Main`: `in-out property <bool> annotate`, `in property <bool> can-annotate`, `callback annotate-changed()`, and `public function reveal-commit(int)`.
- Produces: `Slot::Blame`. `App::reads` gets one more entry.

- [ ] **Step 1: Implement `Editor::annotate`.** Use margin 1 of the first pane with a new style 202: the text color of the line numbers, and the background of the editor. The width is that of the widest label plus one space. `fill_pane` already clears this margin.

- [ ] **Step 2: Load the annotations in `view.rs`.**
  - `can-annotate` is true only while the view shows one text of a file that is not unversioned, added, conflicted, or deleted.
  - With `annotate` on, read `blame::load` through `Slot::Blame` after the text is visible. Before use, compare `App::shown` with its value from before the read, so that a slow result never appears in another file.
  - Keep the lines in `App`, for the click. A refresh loads them again without removing the old ones first.
  - If Git returns an error, show it with `App::error` only after a click on the button or the menu entry. After a refresh, only remove the annotations.

- [ ] **Step 3: Add the button and the menu entries.** The button `Annotate` is visible with `can-annotate`, and `selected` shows the state. The menu entries turn `annotate` on and open the view as a file.

- [ ] **Step 4: Handle the click.** In a merge, where `merging` has a value, `Button(line)` still calls `block_button`. In all other views, it calls `show_commit` with the commit of this line. `show_commit` opens the log, loads the details, selects the row of the commit and scrolls to it. If the commit is not in the list, no row is selected.

- [ ] **Step 5: Test by hand on an invisible desktop.** Expected: the labels match `git blame --date=short`, the click shows the commit, and the merge buttons still work.

- [ ] **Step 6: Run all tests and clippy.** Expected: PASS

- [ ] **Step 7: Commit** with the message `feat: annotate a file`

---

### Task 7: Window tests, speed, and documents

**Files:** Modify `README.md`, `docs/manual-checklist.md`, `docs/roadmap.md`, `docs/superpowers/specs/2026-12-30-find-things-design.md`. Create `docs/images/annotate.png`.

- [ ] **Step 1: Write one window test script for each area, and run them at the same time on separate invisible desktops.** Use a build of this branch.
  1. Filters: all fields, special characters, Enter, Escape, `Clear`, the date menu, `No commits match.`, and a branch click.
  2. History: all three menus, two renames, the diff of each row, and the label. Also make a commit in another program and press F5, and then open another repository.
  3. Annotate: the button, the menus, a click on a commit that a filter hides, and a line that is not committed. Also make a commit in another program and press F5, and switch to another file while Git still runs.
  4. The merge test of 0.2.0 and the message for a merge that has nothing to do.

- [ ] **Step 2: Measure.** Use a generated history of 60,000 commits. Expected: a filter result appears in at most 2 seconds after the last key, and the window reacts to a click during the search. In a normal repository with annotations, private memory is at most 60 MB. The release program is at most 20 MB.

- [ ] **Step 3: Run the suite with Git 2.34.1 first in `PATH`.** Expected: PASS

- [ ] **Step 4: Update the documents.** The README gets a section "Find things" with one picture. The checklist gets the steps of Step 1. The roadmap marks the finished items. The spec gets the decisions of this plan and the status "built".

- [ ] **Step 5: Commit** with the message `docs: describe the log filters, the file history, and Annotate`
