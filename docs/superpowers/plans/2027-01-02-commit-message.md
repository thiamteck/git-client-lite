# Commit messages from Claude Code: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One click writes a short commit message with the installed Claude Code, in the convention of the earlier commits.

**Architecture:** A new module `src/agent.rs` collects the checked changes, writes the question, runs `claude`, and reads the answer. `src/app/generate.rs` connects it to the window: the consent, "Cancel", and the message box. `git.rs` shares its code that runs and cancels a program.

**Tech stack:** Rust 1.100.1, Slint 1.19.1, the installed Git, and the installed Claude Code (tested with 2.1.358).

**Spec:** `docs/superpowers/specs/2027-01-02-commit-message-design.md`

## Global constraints

- Git 2.34 or newer. The program stays below 15 MB.
- The only new direct dependency is `serde_json`, to read the answer. It is already in `Cargo.lock`, through Slint.
- The app never starts `claude` without a click and a stored consent.
- The arguments are exactly those of the spec, always with `--setting-sources ""`. The only tool is `Read`, and only for "File list".
- No test uses the real `claude`, an AI account, or the network. Only task 5 does this, by hand.
- All texts follow the simple-english rules.
- Build and test: `mise exec -- cargo test -j 4`. Each task ends with `cargo clippy --all-targets --locked -- -D warnings` and `cargo fmt --check`.
- Tests do not compare path texts, because the temporary folder on GitHub has a short name.
- Window tests run only through `tests/window/run.ps1`, at most three at a time, and not beside the suite.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed.

## Review focus

1. The user commits while the answer is on its way. The old answer must not land in the empty box for the next commit. Task 4.
2. Some blocks of a file are checked, and others are not. The unchecked text is in no question and in no file of the temporary folder. Task 1.
3. npm installs `claude.cmd`, and not `claude.exe`. The app finds it, and the empty arguments arrive as empty arguments. Task 2.
4. The user closes the window during a run. The program stops, and the temporary folder is gone. Task 4.
5. A repository without a commit, and "Amend" on the first commit. Both give a message. Task 1.

---

### Task 1: Collect the changes and write the question

**Files:** create `src/agent.rs`, `tests/suite/agent.rs`. Modify `src/lib.rs`, `src/commit.rs` (`with_changes`), `src/patch.rs` (make the shared options `pub(crate)`), `src/state.rs`, `tests/suite/main.rs`.

**Interfaces, produces:**

```rust
// src/state.rs
/// How the agent gets the changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Changes { Diff, Files }

// src/agent.rs
/// The most bytes of diffs in a question.
pub const LIMIT: usize = 60 * 1024;
pub struct Request {
    /// One line for each file: the state and the path, as in `git diff --name-status`.
    pub files: Vec<String>,
    /// The diff of each file, in the same order.
    pub diffs: Vec<String>,
    /// The newest first.
    pub subjects: Vec<String>,
    pub branch: String,
}
pub fn collect(git: &Git, entries: &[Entry], parts: &HashMap<String, Choice>, amend: bool) -> Result<Request, GitError>;
pub fn question(request: &Request, way: Changes) -> String;
```

- [ ] **Step 1: Write the failing tests** in `tests/suite/agent.rs`:
  - `has_only_the_checked_blocks`: a file with two blocks, one of them unchecked. `diffs[0]` has the first text. Neither `diffs` nor both questions have the second one. The real index and `git status` are the same as before.
  - `has_each_kind_of_file`: a changed, a new, a deleted, and a renamed file, and a binary file. `files.len() == diffs.len() == 5`, each diff belongs to its file, and the binary one has the line "Binary files" and no content. A text line `diff --git a/x b/x` inside a file does not start a new diff.
  - `amend_has_the_complete_commit`: the last commit changed `a`, and the checked change is in `b`. With `amend`, both files are there, and `subjects` starts with the commit before the last one. Without it, only `b` is there.
  - `the_first_commit`: in a repository without a commit, a new file gives one diff and no subjects. With one commit and `amend`, the file of this commit is there too.
  - `has_the_last_subjects`: with 16 commits and one merge, `subjects` has the 15 newest without the merge. `branch` is the name of the branch, and empty on a detached HEAD.
  - `settings_of_the_user_do_not_change_the_diff`: `diff.noprefix`, `diff.external`, and `color.ui=always` are set. The result is the same.
  - `a_long_diff_is_cut`: one diff of 200 KB and two of 1 KB. The question for `Diff` is shorter than `LIMIT + 8 * 1024`. It has both short diffs complete, all three names, and the text "[The app cut this diff here.]" one time. With a cut inside "文", it is still valid UTF-8.
  - `the_question_for_files_has_no_diff`: it has `1.diff`, the state, the path, and the size of each file, and no changed line.
  - `the_question_without_history`: it asks for a short subject in the imperative, and has no heading for earlier messages.
- [ ] **Step 2: Run them.** `mise exec -- cargo test --test suite agent::`. Expected: a compile error for the missing module.
- [ ] **Step 3: Implement.**
  - `collect` uses `commit::patches` and `commit::with_changes` with the name `lite-message-index`. The base is `HEAD`, with `amend` it is `HEAD^`, and without such a commit it is the result of `git hash-object -t tree --stdin` with empty input.
  - In a repository without a commit, `with_changes` uses `read-tree --empty`, and does not need an existing index.
  - Run `git diff --cached` once with the options of `patch.rs`, but without `--binary` and `--full-index`. Split the result at the lines that start with `diff --git `.
  - For the cut, each diff gets an equal part of `LIMIT`. A diff that needs less gives the rest to the others.
  - The question contains these rules: "Write the commit message for these changes. Write one line only. Follow the convention of the earlier messages: prefix, tense, capital letters, length, and language. Use a ticket number only if the name of the branch contains it. Never invent one. Add no other lines, such as Co-Authored-By."
- [ ] **Step 4: Run the tests,** and also `commit::` and `patch::`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: collect the checked changes for a coding agent`.

### Task 2: Run Claude Code and read the answer

**Files:** modify `src/agent.rs`, `src/git.rs`, `Cargo.toml`, `Cargo.lock`. Test: `tests/suite/agent.rs`.

**Interfaces, consumes:** `Request`, `question`, `Changes`. **Produces:**

```rust
// src/git.rs
/// Runs a program without a window, and writes `input` to it. `Cancel` stops it with all its child processes.
pub(crate) fn run_program(command: Command, input: Vec<u8>, cancel: &Cancel) -> Result<Output, String>;

// src/agent.rs
/// Returns the first `claude.exe` or `claude.cmd` in the folders of `path`, the value of PATH.
pub fn find(path: &OsStr) -> Option<PathBuf>;
/// The temporary folder of this process.
pub fn folder() -> PathBuf;
pub fn ask(program: &Path, request: &Request, way: Changes, limit: Duration, cancel: &Cancel) -> Result<String, GitError>;
/// Returns the message in the JSON answer, or the reason why there is none.
pub fn message(answer: &[u8]) -> Result<String, String>;
```

- [ ] **Step 1: Write the failing tests.** A helper writes `claude.cmd` into a temporary folder. It starts a script with the `sh` of Git. The script stores its arguments, one per line, and its input. It also stores the names and contents of the files in its folder. Then it prints a prepared answer.
  - `sends_the_diff`: the arguments are exactly the list of the spec, with an empty line for `--setting-sources` and for `--tools`. The input is `question(&request, Changes::Diff)`. The folder is empty.
  - `sends_the_list_of_files`: the last two arguments are `--tools` and `Read`. The folder has `1.diff` and `2.diff` with the complete diffs.
  - `deletes_the_folder`: after a success, an error, a time limit, and a cancel, `folder()` does not exist.
  - `stops_at_the_limit`: the program sleeps 30 s, and the limit is 1 s. The call ends in less than 10 s with "Claude Code did not answer in 1 seconds.".
  - `can_be_canceled`: the output of the error is `CANCELED`.
  - `shows_the_error_of_the_program`: exit code 1 with a text on stderr gives this text. Exit code 1 with JSON and `is_error` gives its `result`.
  - `finds_the_program`: it finds `claude.cmd` in the second folder, and takes an `.exe` before a `.cmd` in the same folder. It ignores a folder with the name `claude.exe`, and an empty or relative entry. Without a program, there is no result.
  - `reads_the_message`: a table of answers.

    | `result`, or the answer | Expected |
    |---|---|
    | `feat: add 文 "x"` | the same text |
    | `` `fix: a` ``, `"fix: a"` | `fix: a` |
    | `` \n\nfix: a\n\nCo-Authored-By: x `` | `fix: a` |
    | `feat: quote "a"` | the same text |
    | empty | an error |
    | a line with 121 characters | an error that contains the line |
    | `is_error` is true | an error with the text of `result` |
    | `safety_stops` is 1 | an error |
    | no `safety_stops`, as in an older version | the message |
    | `not JSON` | an error |
- [ ] **Step 2: Run them.** Expected: a compile error for the missing functions.
- [ ] **Step 3: Implement.** Move the code that runs, writes to, and cancels the process from `Git::start` into `run_program`, without a change for Git. The time limit is a second thread that cancels. `find` uses only absolute folders and returns a complete path, so Windows cannot take a program from the current folder.
- [ ] **Step 4: Run the tests,** and then `git::`, `branches::`, and `push::`, because `git.rs` changed. Expected: all pass.
- [ ] **Step 5: Commit** `feat: ask Claude Code for a commit message`.

### Task 3: The settings

**Files:** modify `src/state.rs`, `src/app.rs` (`read_shared`), `src/app/settings.rs`, `ui/settings.slint`. Test: `tests/suite/state.rs`, `tests/window/cases/settings.ps1`.

**Interfaces, consumes:** `state::Changes`. **Produces** in `State`: `pub changes: Changes` (default `Diff`) and `pub agent_consent: bool` (default `false`).

- [ ] **Step 1: Write the failing tests.** `keeps_all_values` gets `changes: Changes::Files` and `agent_consent: true`. New `remembers_how_the_agent_gets_the_changes`: `changes=files` gives `Files`. `changes=diff`, `changes=x`, and no line give `Diff`. `agent_consent=yes` and no line give `false`.
- [ ] **Step 2: Extend `settings.ps1`.** The list "Changes for the commit message" has "Git diff" and "File list", and starts with "Git diff". After "File list" and "OK", `state.txt` has `changes=files`. Escape stores nothing.
- [ ] **Step 3: Run both.** Expected: a compile error, and then "not found: Changes for the commit message".
- [ ] **Step 4: Implement** the list under "Theme" in the same way as the theme. `read_shared` reads both values, because another window can change them.
- [ ] **Step 5: Run the tests.** Expected: all pass. Look at the window in both themes.
- [ ] **Step 6: Commit** `feat: choose how the coding agent gets the changes`.

### Task 4: The icon in the commit tab

**Files:** create `src/app/generate.rs`, `tests/window/cases/generate.ps1`. Modify `src/app.rs`, `src/app/commit_tab.rs`, `ui/commit.slint`, `ui/main.slint`, `ui/theme.slint`, `tests/window/lib.ps1`.

**Interfaces, consumes:** `agent::{find, collect, ask, folder}`, `State::{changes, agent_consent}`. **Produces:**

```rust
impl App {
    pub async fn generate(self: Rc<Self>);
    /// Stops the program. Its answer does not arrive.
    pub fn stop_generate(&self);
}
```

In `CommitTab` of Slint: `in property <bool> has-agent; in property <bool> generating; callback generate(); callback stop-generate();`

- [ ] **Step 1: Write the window test `generate.ps1`.** `lib.ps1` gets `New-Claude $answer $seconds`, which writes a fake `claude.cmd` and puts its folder first in `PATH`. The name of the button is "Generate Commit Message with Claude Code", and "Cancel Commit Message" during a run. The checks:
  - Without `claude` in `PATH`, there is no button. With it, the button is after "History", and "History" is after "Amend".
  - The button is off without a checked change, and during an open merge.
  - The first click asks. "Cancel" starts nothing and stores nothing. "Continue" stores `agent_consent=true`, and the second click does not ask.
  - The answer is in the message box, and no commit exists.
  - With a text in the box, the app asks "Replace the message?". "Cancel" keeps the text.
  - A text that the user types during the run stays.
  - A commit during the run: the box stays empty.
  - Another repository during the run: its message box does not change.
  - "Cancel" ends the run, and no dialog appears.
  - An answer with `is_error` opens the dialog "Generate Commit Message failed", and the box does not change.
  - With `changes=files`, the fake program sees `1.diff`.
  - An edit that is not saved yet is in the question.
  - After the close of the window during a run, the fake program and the temporary folder are gone.
- [ ] **Step 2: Run it** with the release build of task 3. Expected: it fails at the first check for the button.
- [ ] **Step 3: Implement the window.** The order is "Amend", "History", the icon, a stretch, and the gear. The icon is a `Path` in `ui/theme.slint` with the shape of a four-pointed star, and a filled square during a run. The app has no tooltips yet. If the mouse is on the icon for half a second, a small label with the name of the button appears over the message box.
- [ ] **Step 4: Implement `generate.rs`.**
  - Before the question, save an open edit in the same way as `make_patch_now`.
  - The run has its own `Cancel`, and does not use `App::writing`. The user can work during the run.
  - If the repository, "Amend", or the message changed since the start, drop the answer.
  - `commit`, the change of the repository, and the close of the window call `stop_generate`. The close also deletes `agent::folder()`.
  - The app searches for `claude` at its start, on a worker thread.
- [ ] **Step 5: Run** `generate`, `settings`, `daily-helpers`, `author`, `parts`, `close-during-commit`, and `drag`. Expected: all pass. Look at the screenshots in both themes, and in a narrow tab.
- [ ] **Step 6: Commit** `feat: generate a commit message in the commit tab`.

### Task 5: Documents and the complete check

**Files:** modify `PRIVACY.md`, `README.md`, `docs/guide.md`, `docs/ai-commit-message.md`, `docs/roadmap.md`, `docs/manual-checklist.md`, `CHANGELOG.md`.

- [ ] **Step 1: Write the texts.** `PRIVACY.md` says under "What leaves your computer": which data goes to Claude Code, only after a click and a consent, and that the terms of its provider apply. It also names the two new values in `state.txt` and the temporary folder. The guide gets "Generate a commit message" after "Commit", and says that the user must be signed in to Claude Code. The roadmap gets 0.11.0, and keeps the custom command and the other agents under "Not in a release yet". The research document gets the test results and the link to the design.
- [ ] **Step 2: Test with the real Claude Code,** in a copy of this project and with both ways. Use a commit with unchecked blocks, and one with more than 60 KB. Use a history with ticket numbers, and a branch with and without a number. Use a change with a text that tells the agent to read a file outside the folder. Write the results into the ledger. There is no test without a login: the owner decided that the user must be signed in.
- [ ] **Step 3: Read the terms of Anthropic again** for an app that starts the unmodified Claude Code, and write the result into the research document.
- [ ] **Step 4: Run everything:** the unit tests, the suite with the three Git versions and with a short `TEMP`, and all window tests. Measure the size and the memory.
- [ ] **Step 5: Commit** `docs: describe the commit messages from Claude Code`.
- [ ] **Step 6: Review.** One independent reviewer in a separate clone, and then the ponytail review. Fix what makes sense, each fix with a failing test first.
