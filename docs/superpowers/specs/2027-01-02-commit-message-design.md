# Release 0.11.0, commit messages from Claude Code: design

Date: 2027-01-02. Status: the owner approved this design on 2027-01-02.

Items marked "(call)" are decisions that the author made. The owner did not state them. The [research](../../ai-commit-message.md) still applies, except where this design says something else.

## Intent

IntelliJ can write a commit message with a coding agent. The owner wants the same for people who already have Claude Code on the computer and are signed in to it. The message is short, and it follows the convention of the earlier commits.

Decisions of the owner:

- Claude Code is the first agent.
- The message is short, like the existing commits of this project.
- The user can choose how the agent gets the changes: the Git diff or the file list. The Git diff is the default.
- The message follows the convention of the earlier commits.

## Not in this release

- A help for users without a login. The user must be signed in to Claude Code (decision of the owner). Without a login, the app shows the error of Claude Code.
- A custom command, and ready choices for Codex, Copilot, OpenCode, and Antigravity CLI. They stay on the roadmap.
- A message with a body (call).
- A prompt or a model that the user can change (call).
- A message for a merge, a rebase, a cherry-pick, or a revert. Git already gives a message there (call).

## What must not happen

- The app sends changes before the user clicks the button and agrees once.
- The app sends or describes a file or a block that is not checked.
- Text in a change makes the agent write a file, run a command, or read a file outside its folder.
- The app replaces text that the user typed, without a question.
- An error or a refusal of the agent lands in the message box.
- The app commits by itself.

## Approaches

The author compared two ways on 5 real commits of this project, 2 times each, with Claude Sonnet.

| | Git diff | File list, and the agent runs `git diff` |
|---|---|---|
| Time | 2.6 to 4.0 s | 6.2 to 8.1 s |
| Input, normal commit | 2,300 to 10,800 tokens | 10,100 to 18,900 tokens |
| Input, commit with 195 KB | 104,000 tokens | 10,000 to 29,000 tokens |
| Quality | Good | Good |
| Extra text | None | "Co-Authored-By" in 8 of 10 runs |

The second way has a security problem. An agent that is allowed to run `git diff` can also write a file with its option `--output`. A test proved this.

So the file list works in another way. The app writes one diff per file into a temporary folder. The agent gets the list, and can only read files in this folder. In 4 runs on 2 of the commits, this took 3.9 to 4.6 s and 2,600 to 10,400 tokens, without extra text.

## The button

- It is a small icon above the message box, directly after "History", as in IntelliJ. Its tooltip and its name for screen readers are "Generate Commit Message with Claude Code".
- The order in this row becomes the one of IntelliJ: "Amend", "History", the new icon. They are on the left side. The gear for the commit options goes to the right edge of the row (call).
- The source code of IntelliJ defines this order in the group `ChangesView.CommitToolbar`. Plugins add their icon to `Vcs.MessageActionGroup`, after the message history. The help of JetBrains shows its own AI icon there. The author found no picture of the icon of GitHub Copilot.
- If the app does not find `claude` in `PATH`, it hides the button.
- If no change is checked, the button is off. During another command or an open operation, such as a merge, it is also off.
- During the run, the icon becomes a stop icon with the tooltip "Cancel". The time limit is 60 seconds (call).
- If the message box has text, the app asks before it starts.
- The answer goes into the message box. If the user typed something or opened another repository in the meantime, the app drops the answer.

## The first use

The app asks once: "Claude Code sends the checked changes, the branch name, and the last commit messages to its AI provider. This uses your own plan. Continue?" The app remembers a yes for all repositories, in `state.txt`.

## The choice

The settings window gets "Changes for the commit message", with these two values:

- "Git diff" (default): the app sends the diff with the question.
- "File list": the app sends the list, and the agent reads the diffs that it needs.

The choice is for all repositories, in `state.txt`.

## What the agent gets

- The changes come from a private copy of the index with only the checked files and blocks. `commit::with_changes` already makes this copy.
- With "Amend", the changes are the complete new commit, and the examples start with the commit before it.
- The examples are the subjects of the last 15 commits without merges. If there is no commit, the text asks for a short subject in the imperative.
- The text asks for one line in the same convention: prefix, tense, capital letters, length, and language.
- The text contains the branch name. The agent can use a ticket number only from there. In the tests, it used an old number once and invented a number 2 times.
- A binary file is only in the list, without content.
- "Git diff" has a limit of 60 KB, which is about 32,000 tokens (call). Above it, each long diff is cut, so that all files still fit, and the text says so. The question names at most 500 files, and then the number of the others. The first version of this design had a complete list, but 10,000 files made a question of more than 500 KB.

## The call

```
claude -p --output-format json --no-session-persistence --safe-mode --strict-mcp-config --setting-sources "" --model sonnet --system-prompt "<rules>" --tools ""
```

- The question goes to stdin. The app starts the program in a new temporary folder and deletes this folder at the end, also after an error or "Cancel".
- For "File list", the last option is `--tools Read`. The folder then contains the diffs.
- `--setting-sources ""` is important. Without it, a permission in the settings of the user can let the agent read files outside the folder. A test showed this.

## The answer

The app shows an error dialog, and does not touch the message box, in these cases:

- The program fails, reaches the time limit, or returns no valid JSON.
- `is_error` is true, or `safety_stops` is not 0.
- The answer is empty, or its first line has more than 120 characters (call).

One test returned a refusal as a normal answer, with about 170 characters. The author did not see the value of `safety_stops` in that run, so the limit of 120 characters is the second protection.

The app takes the first line that is not empty, and removes quotes and backticks around it.

## Tests

- A small fake `claude` program in the Git suite records its arguments, its input, and its folder, and returns prepared answers. So the tests need no AI account.
- Git suite: unchecked blocks, new, deleted, renamed, and binary files, "Amend", the first commit, the limit of 60 KB, and the deleted folder.
- Window tests: the button, the question at the first use, "Cancel", text that the user typed during the run, an error, and both values of the choice.
- By hand, with the real Claude Code: both ways in this project, and a history with ticket numbers.

## Documents

- `PRIVACY.md` names what leaves the computer, when, and through which program. Its address stays the same.
- The guide, the changelog, the roadmap, and the manual checklist describe the feature.
- Before the release, the author reads the terms of Anthropic again.
