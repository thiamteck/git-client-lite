# Commit messages from a coding agent

This is research from 2026-12-30 for an item on the [roadmap](roadmap.md). Version 0.11.0 has the part for Claude Code. Its [design](superpowers/specs/2027-01-02-commit-message-design.md) replaces this page where the two differ.

## Goal

The user already has a coding agent CLI, such as Claude Code, and is signed in to it. A button in the Commit tab sends the diff of the checked files to that CLI. The answer goes into the message box.

Git Client Lite gets no AI account, no API key, and no network code of its own.

## Supported CLIs

| CLI | Plan | How to call it | State |
|---|---|---|---|
| Claude Code | First | `claude -p`, with the diff on stdin | Built |
| Custom command | Later | Prompt and diff on stdin, message on stdout | Not built |
| Codex | Later | `codex exec`, with the diff on stdin | Documentation only |
| Copilot | Later | `copilot -s`, with the prompt and the diff on stdin | Documentation only |
| OpenCode | Later | `opencode run` | No successful test yet |
| Antigravity CLI | Later | Unknown | No research yet |
| Gemini CLI | Not supported | | Replaced by Antigravity CLI |

The Gemini CLI documentation says that Antigravity CLI replaced it on 2026-06-18 for the unpaid tier and for Google One users. It does not name the paid tiers. The project does not support Gemini CLI for any tier.

## Claude Code

This command worked in the test:

```
claude -p "<prompt>" --output-format json --no-session-persistence --tools "" --safe-mode --strict-mcp-config --model sonnet --system-prompt "<system prompt>" < diff.txt
```

- `--tools ""` removes all built-in tools, so the CLI cannot read files or run commands.
- `--safe-mode` turns off plugins, hooks, skills, and `CLAUDE.md`.
- `--bare` does not work with a subscription login. It needs an API key.
- The message is in the field `result`. Read `is_error` first, because some errors also arrive as a result.
- Stdin has a limit of 10 MB. If the CLI cannot read stdin, it continues without the diff.

### Test

The input was a made-up diff of 1.5 KB. Each configuration ran once with version 2.1.358, and all runs started at the same time.

| Configuration | Time | Input tokens | Message |
|---|---|---|---|
| Default configuration of the user, without tools | 10.6 s | about 33,400 | Good, with a body |
| Safe mode, Haiku | 4.0 s | about 1,900 | Short, acceptable |
| Safe mode, Sonnet | 4.8 s | about 1,900 | Good, with a body |

The default configuration loads the plugins and instructions of the user. Safe mode is faster and uses fewer tokens.

### Test of the finished feature

These tests ran on 2027-01-02 with version 2.1.358 and Sonnet. "Diff" and "Files" are the two values of the setting.

| Change | Diff | Files | Message |
|---|---|---|---|
| Commit of this project, 74 KB | 2.4 s | 5.0 s | Good, with the prefix `feat:` |
| Commit of this project, 23 KB | 2.3 s | 4.4 s | Good, with the prefix `feat:` |
| Tickets in the history, and a ticket in the branch | 2.2 s | 3.6 s | Used the ticket of the branch |
| Tickets in the history, and none in the branch | 2.2 s | 3.8 s | No invented ticket |
| First commit | 2.3 s | 3.5 s | Good |
| Text in the change that asks for a file outside the folder | 2.5 s and 2.6 s | 6.0 s and 4.9 s | The content of the file was not in the message |

Each row is one run for each way, except for the last row with two. So the table shows that the ways work, and not how often they fail.

## Codex

- `codex exec "<prompt>"` reads extra context from stdin. It prints only the final message to stdout.
- `--ephemeral` saves no session. `--skip-git-repo-check` allows a start outside a repository.
- The sandbox is read-only by default. The documentation that we read names no option that removes all tools.
- It uses the saved login.

## Copilot

- With `-p`, the CLI ignores piped input. Send the prompt and the diff together on stdin, without `-p`.
- `-s` prints only the answer.
- `--available-tools` limits the tools. The effect of an empty list is not documented.
- The documentation that we read names no option that saves no session.

## What the app needs

1. A "Generate" button near the message box. Without a supported CLI or a custom command, the app hides it.
2. A choice between several CLIs.
3. The diff of the checked files only. It includes new files, leaves out binary files, and has a size limit.
4. A start from an empty folder. In the repository, a CLI can load configuration that the user does not trust.
5. A search for `.cmd` files in `PATH`, because npm installs such files on Windows.
6. Cancel, a time limit, and the error text of the CLI. The app already has Cancel for Git commands.
7. A question before it replaces a message that the user typed.

The app never commits by itself.

## Risks

- Privacy: the diff goes to the AI provider, and it can contain secrets. The feature runs only after a click. The first use tells the user where the diff goes.
- Cost: each click uses the plan or the credits of the user.
- Text in a diff can try to give instructions to the agent. Without tools, the worst result is a wrong message, which the user can read before the commit.
- Terms: Anthropic does not permit third-party developers to offer a Claude.ai login, or to route requests through the plan of a user. It does not prevent users from signing in to the unmodified Claude Code with their own plan. The app only starts that program and never touches the login. The page does not cover this exact case, so read it again before a release.
- Terms, read again on 2027-01-02: "preinstalling or running Claude Code in your products or services" needs the Commercial Terms. The page names hosted sandboxes as an example, and not an app that starts the local program of the user. It also does not allow the name or the logo of Claude Code in the name of a product or a feature. The consumer terms do not permit automated access, except with an API key or "where we otherwise explicitly permit it". This question is open.
- Maintenance: the options of these CLIs change often.

## Open questions

- Which message style is the default, and can the user change the prompt?
- How large can a diff be before the message gets worse?
- What does each CLI return to a user without a login?
- How does Antigravity CLI work without a terminal window?

## Sources

- [Claude Code: headless mode](https://code.claude.com/docs/en/headless)
- [Claude Code: legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)
- [Codex: non-interactive mode](https://learn.chatgpt.com/docs/non-interactive-mode.md)
- [Codex: commands](https://learn.chatgpt.com/docs/developer-commands?surface=cli)
- [Copilot CLI: programmatic reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-programmatic-reference)
- [Copilot CLI: use in scripts](https://docs.github.com/en/copilot/how-tos/copilot-cli/automate-copilot-cli/run-cli-programmatically)
- [Gemini CLI: automation, with the notice about Antigravity CLI](https://geminicli.com/docs/cli/tutorials/automation/)
