# Git Client Lite Stage 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Publish Git Client Lite so that people can install it with an installer, Scoop, or winget.

**Architecture:** One PowerShell script builds the zip and the installer, on a developer computer and on GitHub. A GitHub Actions workflow runs the tests and that script for each version tag, and then publishes the files. Scoop and winget point to the published files.

**Tech Stack:** Inno Setup 6.7, GitHub Actions (`windows-2025`), Scoop, winget, cargo-about, winresource.

**Spec:** `docs/superpowers/specs/2026-12-24-git-client-lite-design.md`, sections "Right-click menu" and "Distribution (stage 2)"

## Global Constraints

- The public repository is `https://github.com/thiamteck/git-client-lite`.
- The app license is MIT. Slint stays under its royalty-free license, so the About window keeps the `AboutSlint` widget.
- The first public version is `0.1.0`, and its tag is `v0.1.0`. The version comes only from `Cargo.toml`.
- The release files are `git-client-lite-<version>-x64.zip`, `git-client-lite-<version>-x64-setup.exe`, and `SHA256SUMS.txt`.
- The exe has at most 20 MB, and it runs without the Visual C++ runtime package.
- The installer works per user, never asks for administrator rights, and supports a silent install.
- The installer and the app never close a running Git Client Lite without a question. The app can hold a typed commit message or run a Git command.
- No work email address, computer name, or local path is in the published history.
- The files of the first release are not signed. See "Signing" at the end.
- Run every cargo command as `mise exec -- cargo ...`.
- Ask the owner before each public step: the first push, the tag, and the winget pull request.

## Review Focus

1. A silent upgrade during use: the app stays open, the old exe stays complete, and the installer returns an error. The test is in Task 4.
2. A Windows user name with a space or with Chinese characters: the right-click entry opens the folder. The test is in Task 4.
3. An uninstall: the right-click entry goes away, and `%APPDATA%\git-client-lite` stays. The test is in Task 4.
4. A computer without the Visual C++ runtime: the app starts. The test is in Task 2.
5. A tag that does not match `Cargo.toml`: the workflow stops before it publishes. The test is in Task 5.

## Files

| File | Purpose |
|---|---|
| `LICENSE` | MIT license |
| `.cargo/config.toml` | Put the Visual C++ runtime into the exe |
| `about.toml`, `packaging/licenses.hbs` | Collect the licenses of all Rust packages |
| `packaging/app.ico` | Icon of the exe, the menus, and the installer |
| `packaging/setup.iss` | Installer |
| `packaging/build.ps1` | Build all release files |
| `.github/workflows/release.yml` | Test, build, and publish for each tag |
| `bucket/git-client-lite.json` | Scoop manifest |

---

### Task 1: Clean history and license

**Files:** Create `LICENSE`. Modify `Cargo.toml`, `README.md`.

**Interfaces:** Produces: package fields `license = "MIT"`, `description`, and `repository`. Task 3 reads them.

The owner gives the new email address first. The rewrite changes every commit id, and the owner approved it on 2026-12-25.

- [ ] **Step 1: Make a backup outside the project**

Run: `git bundle create <scratch folder>\before-rewrite.bundle --all`, then `git bundle verify` for that file.
Expected: "is okay"

- [ ] **Step 2: Set the address for this repository only**

Run: `git config user.email <new address>`

- [ ] **Step 3: Rewrite the author and the committer of all commits on all branches**

Use `git filter-branch --env-filter` with `GIT_AUTHOR_EMAIL` and `GIT_COMMITTER_EMAIL`, for `-- --all`.

- [ ] **Step 4: Make sure that the content did not change and that the old address is gone**

Run: `git diff <old main id> main`, and `git log main --format='%ae %ce' | sort -u`
Expected: no difference, and only the new address. Keep `refs/original` until the owner agrees to delete it. Task 6 pushes only `main` and the tag, so the old commits stay on this computer.

- [ ] **Step 5: Add the license**

`LICENSE` has the MIT text with `Copyright (c) 2026 thiamteck`. Add the three package fields and a "License" section in `README.md`.

- [ ] **Step 6: Commit** with the message `docs: add the MIT license`

### Task 2: An exe that runs alone

**Files:** Create `.cargo/config.toml`, `packaging/app.ico`. Modify `build.rs`, `Cargo.toml`, `ui/main.slint`.

**Interfaces:** Produces: `git-client-lite.exe` with an icon and version information, and `packaging/app.ico` for Task 4.

A trial build on 2026-12-25 had 13.1 MB and no runtime DLL. The normal build needs `MSVCP140.dll`, `VCRUNTIME140.dll`, and `VCRUNTIME140_1.dll`.

- [ ] **Step 1: Show the problem**

Search the release exe for the names `VCRUNTIME140`, `MSVCP140`, and `api-ms-win-crt`.
Expected: all three are there.

- [ ] **Step 2: Add the static runtime**

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

- [ ] **Step 3: Add the icon and the version information**

Draw one icon with the sizes 16, 32, 48, and 256. Show it to the owner. In `build.rs`, use the build dependency `winresource` to add the icon, `ProductName` "Git Client Lite", and the version. Set the `icon` of the main window too.

- [ ] **Step 4: Build and repeat the search of Step 1**

Expected: no result. The exe has less than 20 MB. `(Get-Item <exe>).VersionInfo.ProductVersion` shows `0.1.0`.

- [ ] **Step 5: Test on a clean Windows**

If the owner has Windows Sandbox turned on, start the exe there. If not, record that this test is open.

- [ ] **Step 6: Run all tests, then commit** with the message `build: put the runtime, an icon, and the version into the exe`

### Task 3: Release files

**Files:** Create `about.toml`, `packaging/licenses.hbs`, `packaging/build.ps1`. Modify `mise.toml`.

**Interfaces:** Produces: `packaging/build.ps1 -OutDir <folder>`. It reads the version from `cargo metadata`, writes the three release files, and stops with an exit code other than 0 at the first error.

- [ ] **Step 1: Add `cargo-about` to `mise.toml`** with a fixed version.

- [ ] **Step 2: Collect the licenses**

`about.toml` accepts only the licenses that the packages use. For Slint, it selects `LicenseRef-Slint-Royalty-free-2.0`. The output is `THIRD-PARTY-LICENSES.html`. Copy the license files of Scintilla and Lexilla next to it.

- [ ] **Step 3: Write `packaging/build.ps1`** for PowerShell 5.1

The steps are: release build with `--locked`, license file, zip, installer (Task 4), hashes. The zip holds the exe, `LICENSE`, the third-party licenses, and both `.reg` files. If `setup.iss` or `ISCC.exe` is missing, the script stops with an error after the zip. This is the normal result until Task 4 is done.

- [ ] **Step 4: Run the script and look at the zip**

Expected: the zip holds exactly the files of Step 3, and the exe from the extracted zip starts.

- [ ] **Step 5: Commit** with the message `build: add the release script`

### Task 4: Installer

**Files:** Create `packaging/setup.iss`. Modify `docs/manual-checklist.md`.

**Interfaces:** Consumes: `packaging/build.ps1` passes `/DAppVersion=<version>`, `/DSourceDir=<folder>`, and `/O<folder>`. Produces: a fixed `AppId`, which winget uses as `ProductCode` with the ending `_is1`.

The owner approves the local install of Inno Setup 6.7 first. The GitHub build machine has 6.7.1, so do not use version 7 features.

- [ ] **Step 1: Write `setup.iss`** with these values

| Directive | Value |
|---|---|
| `AppId` | one new GUID that never changes again |
| `AppName`, `AppPublisher` | `Git Client Lite`, `thiamteck` |
| `PrivilegesRequired` | `lowest` |
| `DefaultDirName` | `{autopf}\Git Client Lite` |
| `ArchitecturesAllowed`, `ArchitecturesInstallIn64BitMode` | `x64compatible` |
| `CloseApplications` | `no` |
| `MinVersion` | `10.0` |

It adds a Start menu entry. The task "Add to the right-click menu" is on by default. It writes the same keys as `install-context.reg`, each with the flag `uninsdeletekey`.

- [ ] **Step 2: Test in this order, and write down each result**

1. Look for an existing right-click entry or install. If one exists, ask the owner before the test.
2. Install with `/VERYSILENT /SUPPRESSMSGBOXES /DIR=<scratch folder>\my app 测试`. Expected: exit code 0, no administrator question, and the three registry entries.
3. Start the command from the registry for a folder and for `C:\`. Expected: the folder opens, and the drive root is accepted.
4. Install again while the app runs. Expected: an exit code other than 0, the app still runs, and the hash of the exe did not change.
5. Close that app and install again. Expected: exit code 0.
6. Uninstall silently. Expected: no exe, no registry keys, no Start menu entry, and `%APPDATA%\git-client-lite` is still there.

If test 4 fails, add a named mutex to the app and set `AppMutex`.

- [ ] **Step 3: Add the six tests to `docs/manual-checklist.md`, then commit** with the message `feat: add the installer`

### Task 5: Release workflow

**Files:** Create `.github/workflows/release.yml`.

**Interfaces:** Consumes: `packaging/build.ps1 -OutDir dist`. Produces: a GitHub release for the tag with the three files.

- [ ] **Step 1: Write the workflow**

- It runs for tags `v*`, and by hand with `workflow_dispatch`. A run by hand builds everything and publishes nothing.
- The job uses `windows-2025`. The only write permission is `contents: write`, for the publish job.
- The first step compares the tag with `v` plus the version in `Cargo.toml`. If they differ, the workflow stops.
- Then it runs `cargo clippy`, `cargo test`, and `packaging/build.ps1`.
- It publishes with `gh release create --draft`. The owner looks at the draft and publishes it.
- Pin each action to a full commit id.

- [ ] **Step 2: Test the tag comparison on this computer** with `v0.1.0` and `v9.9.9`

Expected: the first passes, and the second stops with a clear message.

- [ ] **Step 3: Commit** with the message `ci: build and publish releases`

### Task 6: First public release

Each step needs the approval of the owner.

- [ ] **Step 1:** The owner signs in with `gh auth login` as `thiamteck`.
- [ ] **Step 2:** Search all commits of `main` for the work address, the computer user name, and local paths. Expected: no result.
- [ ] **Step 3:** Create the public repository and push only `main`.
- [ ] **Step 4:** Start the workflow by hand. Expected: green, and the three files are in the run.
- [ ] **Step 5:** Push the tag `v0.1.0`. Download the draft files, compare the hashes, and repeat tests 2 and 6 of Task 4. Then the owner publishes the draft.

### Task 7: Scoop

**Files:** Create `bucket/git-client-lite.json`. Modify `README.md`.

- [ ] **Step 1: Write the manifest** with the zip address and hash of `v0.1.0`

`post_install` fills `$app_path` in both `.reg` files, as the Rebased manifest does. `$app_path` uses the `current` folder, so that the entry works after an update. `notes` shows the `reg import` command. `uninstaller` removes the entry only for `uninstall`, not for `update`. Add `checkver` "github" and `autoupdate`.

- [ ] **Step 2: Test** `scoop install <path to the manifest>`, the `reg import` command, the start of the app, and `scoop uninstall`

Expected: the entry works after the import, and it is gone after the uninstall.

- [ ] **Step 3: Add the Scoop commands to `README.md`, then commit** with the message `feat: add the Scoop manifest`

### Task 8: winget

**Files:** Modify `README.md`. The version, installer, and `en-US` files go only to `microsoft/winget-pkgs`, so that no second copy gets out of date.

- [ ] **Step 1: Write the manifests** for `thiamteck.GitClientLite`: `InstallerType: inno`, `Scope: user`, and `Architecture: x64`. Do not add a dependency on `Git.Git`, because winget does not see a Git from Scoop and could install a second one. Use the schema version that the `winget-pkgs` template names on that day.
- [ ] **Step 2:** Run `winget validate --manifest <folder of the files>`. Expected: it succeeds.
- [ ] **Step 3:** Run `winget install --manifest <folder of the files>`, start the app, and uninstall. This needs the winget setting `LocalManifestFiles`, which an administrator turns on. Ask the owner first.
- [ ] **Step 4:** After approval, send the pull request to `microsoft/winget-pkgs`. The owner signs the contributor agreement of Microsoft. A moderator reviews the request, so the date of the result is not in our control.
- [ ] **Step 5:** After the merge, add the `winget install` command to `README.md`.

## Signing

The first release is not signed, so Windows can show a SmartScreen warning.

- SignPath Foundation signs open source projects for free. It accepts only projects that are already released and have "a certain verifiable reputation", and it can refuse. The publisher name on the certificate is "SignPath Foundation".
- Its terms allow no component that is not open source. The Slint royalty-free license is probably a problem. Slint is also available under GPL-3.0, so a signed build possibly needs that choice. Ask SignPath before the application.
- A signature does not remove the warning at once. Microsoft says that a new signed file can still show it until the file or the publisher has enough reputation.
- Apply after the first releases have users. The workflow then gets one more step between the build and the publish step.
