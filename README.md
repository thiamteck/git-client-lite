# Git Client Lite

**A small Git client for Windows that uses about 15 MB of memory.** It is inspired by the Git client of IntelliJ IDEA: check the files that you want, and commit them. There is no staging step.

We love the Git client of IntelliJ, but we need the RAM for something else. So yes, let us rewrite it in Rust.

| Open repository | Private memory | Working set |
| --- | --- | --- |
| A small one, with a diff | 15 MB | 48 MB |
| One with 60,000 commits, with a diff | 20 MB | 52 MB |

Private memory belongs to the app alone. The working set also counts Windows files that other programs share. The program is one file of 15 MB. We measured the release build on one Windows 11 laptop on 2027-01-02. The Git commands that the app starts are not in these numbers.

![The Commit tab with checked files, a diff, and the log](docs/images/commit.png)

## Features

The [user guide](docs/guide.md) explains each feature, with more pictures.

- Commit: check files, blocks, or single lines, and commit them. You can also edit the file in the diff, in two columns or in one.
- Commit messages: let Claude Code write one in the style of your earlier commits, if you have it on your computer.
- Push and pull: see the commits before a push, and select merge or rebase for a pull. A safe force push is possible.
- Branches and tags: create, compare, and delete them. Favorite branches come first.
- Worktrees: work on two branches at the same time, each in its own folder and window.
- Stash: put your open changes away, and bring them back later.
- Log: filter by text, author, path, and date. See the history of a file or of some lines, and who changed each line.
- Merge and rebase: solve conflicts in three panes, with yours, the result, and theirs.
- Changelists: keep two pieces of work apart, also in the same file.
- History: cherry-pick, revert, squash, drop, and undo commits, and edit older messages.
- Files: open every file, also files without changes, with the editor engine of Notepad++.
- Patches: create and apply patch files, also through the clipboard.
- Repositories: clone, create, and manage remotes.
- Settings: select a dark or a light theme, and protect branches from a force push.

## Install

You need Windows 10 or 11, and Git 2.34 or later in `PATH`.

Download the installer from the [latest release](https://github.com/thiamteck/git-client-lite/releases/latest). It installs the app for your user, without administrator rights, and it can add the right-click entry.

The installer is not signed, so Windows can show a SmartScreen warning. Compare the file with `SHA256SUMS.txt` of the release. If the hash is the same, select "More info", and then "Run anyway".

You can also use [Scoop](https://scoop.sh):

```powershell
scoop bucket add git-client-lite https://github.com/thiamteck/git-client-lite
scoop install git-client-lite/git-client-lite
```

Scoop does not add the right-click entry by itself. To add it, run this command once. `scoop uninstall` removes the entry.

```powershell
reg import "$(scoop prefix git-client-lite)\install-context.reg"
```

The entry "Open Folder in Git Client Lite" opens a folder or a drive in the app. On Windows 11, it is under "Show more options".

## More

- [Changelog](CHANGELOG.md): the changes of each version
- [Roadmap](docs/roadmap.md): what comes next
- [Development](docs/development.md): how to build and test the app
- [Privacy policy](PRIVACY.md): the app collects no data, and sends changes to Claude Code only if you ask for a message

## License

The code of Git Client Lite has the [MIT license](LICENSE).

The app uses [Slint](https://slint.dev) under its royalty-free license, and [Scintilla and Lexilla](https://www.scintilla.org). The About window shows the Scintilla license.

IntelliJ IDEA is a product of JetBrains. This project has no connection to JetBrains.
