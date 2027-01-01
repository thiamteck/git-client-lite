param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false; G config commit.gpgsign false
function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
foreach ($i in 1..6) { W "f$i.txt" "$i`n"; G add -A; G commit -qm "Change $i" }
W 'f1.txt' "open work`n"; G branch other HEAD~3
function Log { G log --format=%s }
$env:APPDATA | Out-Null; "width=1200`nheight=800`nlog_height=330`nlog_open=true`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
try {
  Start-Lite $R; Check 'log' { Has 'Change 6' }
  Right-Ref 'Change 4'; "menu: $(Items)"; Shot 'menu' (Get-Popup 'Menu'); Pick 'Edit Commit Message...'; [void](Until { (Get-Popup 'Edit Commit Message') -ne $z }); $d = Get-Popup 'Edit Commit Message'; Shot 'edit' $d
  "old: $(Get-Value 'Commit message' (Get-Root $d))"; Set-Value 'Commit message' "Better 4`n`n# body" (Get-Root $d); Press 'Save' (Get-Root $d); Check 'edited' { (Log) -eq 'Change 6|Better 4|Change 3|Change 2|Change 1' -or (Log) -eq 'Change 6|Change 5|Better 4|Change 3|Change 2|Change 1' }; "body: $(G log -1 --format=%b HEAD~2)"; Check 'row' { Has 'Better 4' }
  Mod-Click 'Change 5'; Mod-Click 'Change 3' 0x10; Right-Ref 'Better 4'; "range: $(Items)"; Send-Key (Get-Popup 'Menu') 0x1B; Shot 'range'; Mod-Click 'Change 3' 0x11; Mod-Click 'Better 4' 0x11; Mod-Click 'Change 3' 0x11; Shot 'toggle'; Right-Ref 'Change 5'; "several: $(Items)"; Pick 'Compare'; Start-Sleep 1; Check 'files of the range' { (Has 'f4.txt') -and (Has 'f5.txt') }; Shot 'compare'; Mod-Click 'Change 5'; Mod-Click 'Better 4' 0x10
  Right-Ref 'Better 4'; Pick 'Squash Commits...'; [void](Until { (Get-Popup 'Squash Commits') -ne $z }); $d = Get-Popup 'Squash Commits'; "squash: $((Get-Value 'Commit message' (Get-Root $d)) -replace '\s+', ' ')"; Shot 'squash' $d; Set-Value 'Commit message' 'Both' (Get-Root $d); Press 'Squash' (Get-Root $d)
  Check 'squashed' { (Log) -eq 'Change 6|Both|Change 3|Change 2|Change 1' }; Check 'row Both' { Has 'Both' }
  Mod-Click 'Change 6'; Mod-Click 'Change 3' 0x11; Right-Ref 'Change 3'; Pick 'Drop Commits...'; Dialog 'Drop Commits is not possible' $null 'Close'; "said: $said"
  Mod-Click 'Both'; Right-Ref 'Both'; Pick 'Drop Commit...'; Dialog 'Drop this commit?' $null 'Drop'; "said: $said"; Check 'dropped' { (Log) -eq 'Change 6|Change 3|Change 2|Change 1' }; "f4: $(Test-Path "$R\f4.txt"), f1: $([IO.File]::ReadAllText("$R\f1.txt").Trim())"; Check 'idle' { (Find 'Pull').Current.IsEnabled }
  Right-Ref 'Change 2'; Pick 'Reset Current Branch to Here...'; [void](Until { (Get-Popup 'Reset Current Branch') -ne $z }); $d = Get-Popup 'Reset Current Branch'; "reset: $((Texts2 (Get-Root $d)) -join ' / ')"; Shot 'reset' $d; Send-Key $d 0x28; Shot 'reset2' $d; Press 'Reset' (Get-Root $d)
  Check 'reset' { (Log) -eq 'Change 2|Change 1' }; "status: $(G status --porcelain), f3: $(Test-Path "$R\f3.txt")"
  Start-Sleep 1; Right-Ref 'other'; "ref menu: $(Items)"; Pick 'Compare with Current'; Check 'files of the comparison' { Has 'f3.txt' }; Shot 'branches'
  function Amend-On { (Find 'Amend').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState }
  Toggle 'Amend'; Start-Sleep 1; "amend: $(Amend-On), message: $(Get-Value 'Commit message')"; Right-Ref 'Change 2'; Pick 'Edit Commit Message...'; [void](Until { (Get-Popup 'Edit Commit Message') -ne $z }); $d = Get-Popup 'Edit Commit Message'; Set-Value 'Commit message' 'Last' (Get-Root $d); Press 'Save' (Get-Root $d); Check 'last edited' { (Log) -eq 'Last|Change 1' }; Check 'amend is off' { (Amend-On) -eq 'Off' -and -not (Get-Value 'Commit message') }
  "dialogs left: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
