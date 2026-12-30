# Roadmap

This list has features of the IntelliJ Git client that Git Client Lite does not have yet. The order is a plan, and it can change. Nothing here has a date.

## 0.3.0: Find things

These features only read the repository.

- [x] Search the log by text or hash
- [x] Filter the log by author, date, or path
- [x] History of one file
- [x] Annotate: show who changed each line in the file view
- [x] Show a message after a merge of a branch that is already merged

## 0.4.0: Branches, commits, and stash

Build the parts in this order. The right-click menu comes first, because other parts need it. Stash, cherry-pick, and revert can all end in conflicts, so they share one extension of the merge screen.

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

## 0.5.0: Parts of a file

- [ ] Commit single blocks
- [ ] Revert one block
- [ ] Highlight the changed words in a line
- [ ] Commit single lines. This part can move to a later release.

## Not in a release yet

### Commit messages from a coding agent

The user already has the agent on the computer. See the [research](ai-commit-message.md).

- [ ] Generate a message with Claude Code
- [ ] Generate a message with a custom command
- [ ] Add ready choices for Codex, Copilot, OpenCode, and Antigravity CLI

### Commit

- [ ] Message history
- [ ] Set the author and the sign-off line
- [ ] Changelists

### Diff

- [ ] Edit the file in the diff
- [ ] One-column view
- [ ] Ignore spaces
- [ ] Create and apply a patch file

### Log

- [ ] History of selected lines
- [ ] Compare two commits or two branches
- [ ] Reset the branch to a commit
- [ ] Edit an older message, squash, and drop

### Branches, pull, and push

- [ ] Preview the commits before a push
- [ ] Safe force push with `--force-with-lease`
- [ ] Rebase, and solve its conflicts in the app
- [ ] Select merge or rebase for a pull
- [ ] Favorite branches

### Repositories

- [ ] Clone a repository
- [ ] Create a repository
- [ ] Manage remotes
- [ ] Worktrees
- [ ] Solve a conflict in a submodule

### Other

- [ ] Add a file to `.gitignore`
- [ ] Show the Git commands that the app runs
- [ ] Light theme

## Not planned

- Shelve. Stash covers the same need.
- Several repositories in one window. Each repository opens its own window.
- Checks before a commit. Git hooks do this.
- Pull requests, and other GitHub or GitLab features.
- Gemini CLI for commit messages. Antigravity CLI replaced it.
