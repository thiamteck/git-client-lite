# Roadmap

This list has features of the IntelliJ Git client that Git Client Lite does not have yet. The order is a plan, and it can change. Nothing here has a date.

## 0.3.0: Find things, branches, commits, and stash

### Find things

These features only read the repository.

- [x] Search the log by text or hash
- [x] Filter the log by author, date, or path
- [x] History of one file
- [x] Annotate: show who changed each line in the file view
- [x] Show a message after a merge of a branch that is already merged

### Branches, commits, and stash

1. Branches and tags
   - [x] Right-click menu on a commit in the log
   - [x] Start a branch from a commit or from another branch
   - [x] Delete a branch
   - [x] Rename a branch
   - [x] Create, delete, and push tags
2. Conflicts
   - [x] Solve conflicts of a stash, a cherry-pick, and a revert in the merge screen
3. Stash
   - [x] Stash the open changes, with a message
   - [x] List, apply, and drop stashes
4. Commits
   - [x] Cherry-pick a commit
   - [x] Revert a commit
   - [x] Undo the last commit

## 0.4.0: Parts of a file, push, and rebase

- [x] Commit single blocks
- [x] Revert one block
- [x] Highlight the changed words in a line
- [x] Preview the commits before a push
- [x] Safe force push with `--force-with-lease`
- [x] Rebase, and solve its conflicts in the app
- [x] Select merge or rebase for a pull

## 0.5.0: Change the history

- [x] Compare two commits or two branches
- [x] Reset the branch to a commit
- [x] Edit an older message, squash, and drop
- [x] Message history
- [x] Ignore spaces in the diff
- [x] Add a file or a folder to `.gitignore`
- [x] Clone and create a repository
- [x] Manage remotes

## 0.6.0: Edit in the diff, and commit lines

- [x] Edit the file in the diff
- [x] Commit single lines
- [x] Remember merge or rebase for a pull
- [x] Show the Git commands that the app runs

## 0.7.0: Changelists

- [x] Changelists with files and single blocks
- [x] Set the author and the sign-off line
- [x] Favorite branches

## 0.8.0: History of lines, patch files, and a light theme

- [x] History of selected lines
- [x] Create and apply a patch file
- [x] Change the list of branches that do not allow a force push
- [x] Light theme

## 0.9.0: Worktrees, and a diff in one column

- [x] Create, open, and delete a worktree
- [x] One-column view of a diff, with editing

## 0.10.0: Drag and drop, and conflicts in submodules

- [x] Drag and drop between changelists
- [x] Solve a conflict in a submodule

## 0.11.0: Commit messages from Claude Code

The user already has Claude Code on the computer, and is signed in to it. See the [research](ai-commit-message.md).

- [x] Generate a message with Claude Code
- [x] Select if the agent gets the Git diff or the list of files

## Not in a release yet

### Commit messages from a coding agent

The user already has the agent on the computer. See the [research](ai-commit-message.md).

- [ ] Generate a message with a custom command
- [ ] Add ready choices for Codex, Copilot, OpenCode, and Antigravity CLI

## Not planned

- Shelve. Stash covers the same need.
- Single lines of one block in different changelists. IntelliJ does not have this either.
- Several repositories in one window. Each repository opens its own window.
- Checks before a commit. Git hooks do this.
- Pull requests, and other GitHub or GitLab features.
- Gemini CLI for commit messages. Antigravity CLI replaced it.
