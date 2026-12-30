# Roadmap

This list has features of the IntelliJ Git client that Git Client Lite does not have yet. The order is a proposal, and it can change. Nothing here has a date.

## Next

1. Log search and filters
   - [ ] Search by text or hash
   - [ ] Filter by author, date, or path
   - [ ] History of one file
2. Annotate
   - [ ] Show who changed each line in the file view
3. Branches
   - [ ] Delete a branch
   - [ ] Rename a branch
   - [ ] Start a branch from a commit or from another branch
4. Stash
   - [ ] Stash the open changes, with a message
   - [ ] List, apply, and drop stashes
5. Actions on a commit in the log
   - [ ] Cherry-pick
   - [ ] Revert
   - [ ] Solve their conflicts in the merge screen
6. Commit a part of a file
   - [ ] Commit single blocks
   - [ ] Commit single lines
7. Commit messages from a coding agent that the user already has ([research](ai-commit-message.md))
   - [ ] Generate a message with Claude Code
   - [ ] Generate a message with a custom command
   - [ ] Add ready choices for Codex, Copilot, OpenCode, and Antigravity CLI

## Later

### Commit

- [ ] Undo the last commit
- [ ] Message history
- [ ] Set the author and the sign-off line
- [ ] Changelists

### Diff

- [ ] Highlight the changed words in a line
- [ ] Revert one block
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

- [ ] Rebase, and solve its conflicts in the app
- [ ] Select merge or rebase for a pull
- [ ] Favorite branches
- [ ] Preview the commits before a push
- [ ] Safe force push with `--force-with-lease`
- [ ] Create, delete, and push tags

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
- [ ] Show a message after a merge of a branch that is already merged

## Not planned

- Shelve. Stash covers the same need.
- Several repositories in one window. Each repository opens its own window.
- Checks before a commit. Git hooks do this.
- Pull requests, and other GitHub or GitLab features.
- Gemini CLI for commit messages. Antigravity CLI replaced it.
