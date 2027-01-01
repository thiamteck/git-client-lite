param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false
[IO.File]::WriteAllText("$R\a.txt", "one`n"); G add -A; G commit -qm 'First commit'
# Git forgets the file, but it stays on the disk. The app commits this through its copy of the index.
[void](G rm -q --cached a.txt); [IO.File]::WriteAllText("$R\.git\info\exclude", "a.txt`n")
[IO.File]::WriteAllText("$R\.git\hooks\pre-commit", "#!/bin/sh`nsleep 6`n")
function Set-Value($name, $text, $root) { $c = New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name)), (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::Edit))); $root.FindFirst($Scope::Descendants, $c).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 300 }
try {
  Start-Lite $R; Check 'file is in the list' { Has 'a.txt' }; "before: $(G status --porcelain)"
  Set-Value 'Commit message' 'forget it' (Get-Root); Press 'Commit'; Press-Last 'Commit'
  Check 'commit runs' { Test-Path "$R\.git\lite-index" }; Shot 'running'
  $title = 'Close during a Git command?'
  Close-Window; [void](Until { (Get-Popup $title) -ne $z -or $p.HasExited } 2500); Check 'app asks' { (Get-Popup $title) -ne $z } 500
  if (-not $p.HasExited) {
    Shot 'ask' (Get-Popup $title); Press 'Cancel' (Get-Root (Get-Popup $title)); Check 'app is open' { -not $p.HasExited } 500
    Close-Window; [void](Until { (Get-Popup $title) -ne $z } 2500); Press 'Close' (Get-Root (Get-Popup $title)); Check 'app closed' { $p.HasExited } 3000
  }
  Check 'commit is complete' { (G log -1 --format=%s) -eq 'forget it' } 15000
  Start-Lite $R; Close-Window; Check 'closes without a question' { $p.HasExited } 3000
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
