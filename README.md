# Git Client Lite

**A small Git client for Windows, inspired by the Git client of IntelliJ IDEA.** Check the files that you want, and commit them. There is no staging step.

- The Commit tab groups files into "Changes" and "Unversioned Files".
- The Files tab opens every file, also files without changes.
- The diff and the file view use Scintilla, the engine of Notepad++.
- The log shows the history of local and remote branches.
- Fetch, pull, push, and branch switches are in the top bar.

This version cannot merge. If two branches have different new commits, merge them in a terminal.

## Requirements

- Windows 10 or 11
- Git 2.34 or later in `PATH`

## Build

Install [mise](https://mise.jdx.dev) and the C++ build tools of Visual Studio. Then run these commands in this folder:

```powershell
mise install
mise exec -- cargo build --release
```

mise puts the build files in `.cargo-target\git-client-lite` in your user profile, not in this folder. The program is in the subfolder `release`. Give it a folder to open that repository:

```powershell
& "$env:USERPROFILE\.cargo-target\git-client-lite\release\git-client-lite.exe" C:\path\to\repository
```

## Right-click menu

These commands add "Open Folder in Git Client Lite" to the right-click menu of folders and drives for your user. Set `$exe` to the place where the program stays.

```powershell
$exe = "C:\Tools\git-client-lite.exe"
$text = (Get-Content packaging\install-context.reg -Raw).Replace('$app_path', $exe.Replace('\', '\\'))
$text | Out-File "$env:TEMP\git-client-lite.reg" -Encoding unicode
reg import "$env:TEMP\git-client-lite.reg"
```

On Windows 11, the entry is under "Show more options". To remove it, run this command:

```powershell
reg import packaging\uninstall-context.reg
```

## Tests

```powershell
mise exec -- cargo test
```

The tests for the windows are in [docs/manual-checklist.md](docs/manual-checklist.md).

## License

The code of Git Client Lite has the [MIT license](LICENSE).

The app uses [Slint](https://slint.dev) under its royalty-free license, and [Scintilla and Lexilla](https://www.scintilla.org). The About window shows the Scintilla license.

IntelliJ IDEA is a product of JetBrains. This project has no connection to JetBrains.
