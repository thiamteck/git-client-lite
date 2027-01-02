param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; $Bare = "$R.git"; $File = "$R\.git\git-client-lite.txt"
git init -q --bare -b main $Bare; git init -q -b main $R
function C($t, $m) { [IO.File]::WriteAllText("$R\a.txt", $t); G add -A; G commit -qm $m }
function Open-Settings { Press 'Repository'; Pick 'Settings...'; $script:d = Wait-Popup 'Settings'; $script:dialog = Get-Root $d }
function Names { Get-Value 'Protected branches' (Get-Root (Get-Popup 'Settings')) }
function Can-Force { Press 'Push'; $w = Wait-Popup 'Push Commits'; $e = Find 'Force Push...' (Get-Root $w); $script:force = $e -and $e.Current.IsEnabled; Press 'Cancel' (Get-Root $w); Check 'the push window is closed' { (Get-Popup 'Push Commits') -eq $z } }
C "1`n" 'base'; G remote add origin $Bare; C "2`n" 'old'; G push -q -u origin main; G switch -qc dev; G push -q -u origin dev
G commit -q --amend -m 'new dev'; G switch -q main; G commit -q --amend -m 'new main'
try {
  Start-Lite $R; Check 'log' { Has 'new main' }
  Can-Force; Check 'main is protected' { -not $force } 200
  Open-Settings; Check 'the default' { (Names) -eq 'main;master' }; Shot 'a-settings' $d
  Set-Value 'Protected branches' 'dev' $dialog; [T]::Key($d, 0x1B); Check 'closed' { (Get-Popup 'Settings') -eq $z }; Check 'Escape stores nothing' { -not (Test-Path $File) } 200
  Open-Settings; Check 'still the default' { (Names) -eq 'main;master' }; Press 'OK' $dialog; Check 'closed again' { (Get-Popup 'Settings') -eq $z }; Check 'no change stores nothing' { -not (Test-Path $File) } 200
  Open-Settings; Set-Value 'Protected branches' ' dev;release/* ' $dialog; [T]::Key($d, 0x0D); Check 'stored' { (Get-Content $File) -contains 'protected=dev;release/*' }
  # How a coding agent gets the changes
  $state = "$env:APPDATA\git-client-lite\state.txt"; 
  function Box { All (Is $A::NameProperty 'Changes for the commit message') $dialog | ? { $_.Current.ControlType -eq $Types::ComboBox } }
  function Way { (Box).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value }
  function Set-Way($entry) { Send-Click (Box) 100 -handle $d; Send-Click (All (Is $A::NameProperty $entry) $dialog | Select-Object -Last 1) 40 -handle $d; Check "chosen: $entry" { (Way) -eq $entry } }
  Open-Settings; Check 'the diff is the default' { (Way) -eq 'Git diff' }; Set-Way 'File list'; [T]::Key($d, 0x1B); Check 'Escape keeps the diff' { -not (Select-String -Quiet 'changes=files' $state) } 200
  Open-Settings; Set-Way 'File list'; Shot 'c-files' $d; Press 'OK' $dialog; Check 'the list is stored' { (Get-Content $state) -contains 'changes=files' }
  Open-Settings; Check 'the list is shown' { (Way) -eq 'File list' }; [T]::Key($d, 0x1B)
  Can-Force; Check 'main is not protected' { $force } 200
  G switch -q dev; Send-Key $h 0x74; Check 'dev' { Has 'new dev' }; Start-Sleep 1; Can-Force; Check 'dev is protected' { -not $force } 200
  Open-Settings; Check 'the names of the user' { (Names) -eq 'dev;release/*' }; Set-Value 'Protected branches' '' $dialog; Press 'OK' $dialog; Check 'empty' { (Get-Content $File) -contains 'protected=' }
  Can-Force; Check 'nothing is protected' { $force } 200
  # The other entries of the menu still do the correct thing.
  Press 'Repository'; Pick 'About Git Client Lite'; $about = Wait-Popup 'About Git Client Lite'; Close-Window $about; Check 'About is closed' { (Get-Popup 'About Git Client Lite') -eq $z }
  Stop-Lite; Start-Lite $Out; Press 'Repository'; Pick 'Settings...'; $d = Wait-Popup 'Settings'; Check 'no repository' { $e = All (Is $A::NameProperty 'Protected branches') (Get-Root $d) | ? { $_.Current.ControlType -eq $Types::Edit }; $e -and -not $e.Current.IsEnabled }; Shot 'b-none' $d
  Press 'OK' (Get-Root $d); Check 'closed without a repository' { (Get-Popup 'Settings') -eq $z }
  Press 'Repository'; Pick (Split-Path $R -Leaf); Check 'a recent folder opens' { Has 'new dev' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
