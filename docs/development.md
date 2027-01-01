# Development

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

## Right-click menu for your own build

Run these commands in the folder of this project:

```powershell
$exe = "$env:USERPROFILE\.cargo-target\git-client-lite\release\git-client-lite.exe"
$text = (Get-Content packaging\install-context.reg -Raw).Replace('$app_path', $exe.Replace('\', '\\'))
$text | Out-File "$env:TEMP\git-client-lite.reg" -Encoding unicode
reg import "$env:TEMP\git-client-lite.reg"
```

To remove the entry, run this command:

```powershell
reg import packaging\uninstall-context.reg
```

If you use the zip, run the same commands in the folder of the zip files. Set `$exe` to the full path of `git-client-lite.exe` there, and leave out `packaging\`.

## Tests

```powershell
mise exec -- cargo test
```

The window tests operate the release build as a user does. Each test has its own invisible desktop, so nothing appears on your screen. They need Git for Windows, and all of them together take about 8 minutes:

```powershell
mise exec -- cargo build --release
powershell -ExecutionPolicy Bypass -File tests\window\run.ps1
```

To run only some tests, add their names, for example `merge rebase`. The names are the files in `tests\window\cases`.

Before a release, also do the tests in [manual-checklist.md](manual-checklist.md).
