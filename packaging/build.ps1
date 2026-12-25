# Builds the zip, the installer, and their hashes. Needs mise and Inno Setup 6.
param([Parameter(Mandatory)][string]$OutDir)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."

function Assert-Success([string]$step) {
    if ($LASTEXITCODE -ne 0) { throw "$step failed with exit code $LASTEXITCODE" }
}

$metadata = mise exec -- cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
Assert-Success 'cargo metadata'
$version = ($metadata.packages | Where-Object name -eq 'git-client-lite').version
$name = "git-client-lite-$version-x64"

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is not installed' }

$OutDir = (New-Item -ItemType Directory -Force $OutDir).FullName
if (Get-ChildItem $OutDir) { throw "$OutDir is not empty" }
$files = (New-Item -ItemType Directory "$OutDir\$name").FullName

mise exec -- cargo build --release --locked
Assert-Success 'cargo build'
# The build gets only the packages for Windows, but cargo-about reads the list for all systems.
mise exec -- cargo fetch --locked
Assert-Success 'cargo fetch'
mise exec -- cargo-about generate --offline --fail -o "$files\THIRD-PARTY-LICENSES.html" packaging\licenses.hbs
Assert-Success 'cargo-about'
Copy-Item "$($metadata.target_directory)\release\git-client-lite.exe", LICENSE, packaging\*.reg $files
$rust = mise exec -- rustc --print sysroot
Assert-Success 'rustc'
Copy-Item "$rust\share\doc\rust\COPYRIGHT-library.html" "$files\Rust-Library-Licenses.html"
Copy-Item scintilla-sys\scintilla\License.txt "$files\Scintilla-License.txt"
Copy-Item scintilla-sys\lexilla\License.txt "$files\Lexilla-License.txt"

Compress-Archive "$files\*" "$OutDir\$name.zip"
& $iscc /Qp "/DAppVersion=$version" "/DSourceDir=$files" "/O$OutDir" packaging\setup.iss
Assert-Success 'Inno Setup'

$sums = foreach ($file in "$name.zip", "$name-setup.exe") {
    "$((Get-FileHash "$OutDir\$file").Hash.ToLower())  $file`n"
}
[IO.File]::WriteAllText("$OutDir\SHA256SUMS.txt", -join $sums)
Remove-Item -Recurse $files
Get-ChildItem $OutDir | Select-Object Name, Length
