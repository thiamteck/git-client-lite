param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
function Last($format) { G log -1 "--format=$format" }
function Author-Text { (Texts2) -match '^Author: ' -join '' }
function Commit-It($message) { Set-Value 'Commit message' $message; Press-Last 'Commit' 0; Check "commit $message" { (Last '%s') -eq $message } }
$title = 'Commit Options'; $line = 'Signed-off-by: T <t@example.invalid>'
function Field($root, $name) { All (Is $A::NameProperty $name) $root | ? { $_.Current.ControlType -eq $Types::Edit } | Select-Object -First 1 }
function Write-Author($root, $text) { (Field $root 'Author').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 300 }
Put 'a.txt' "one`n"; G add -A; G commit -qm base --author 'Ann Lee <ann@example.invalid>'
G switch -qc side; Put 'a.txt' "side`n"; G commit -qam side --author 'Ben <ben@example.invalid>'; G switch -q main; Put 'a.txt' "two`n"
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Shot 'a-start'
  Press $title; $d = Wait-Popup $title; $dialog = Get-Root $d; Write-Author $dialog 'Sam'; Press 'OK' $dialog; Check 'the form is wrong' { (Texts $d) -contains 'Use the form Name <email>.' -or (Texts2 $dialog) -contains 'Use the form Name <email>.' }; Shot 'b-wrong' $d
  Write-Author $dialog 'Sam Reader <sam@example.invalid>'; (Find 'Sign-off commit' $dialog).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Press 'OK' $dialog
  Check 'the author is visible' { (Author-Text) -eq 'Author: Sam Reader <sam@example.invalid>' }; Shot 'c-author'
  # A failed commit keeps the author.
  [IO.File]::WriteAllText("$R\.git\hooks\pre-commit", "#!/bin/sh`nexit 1`n"); Set-Value 'Commit message' 'no'; Press-Last 'Commit' 0; Dialog 'Commit failed' $null 'Close'; Check 'the author stays' { Author-Text }; Remove-Item "$R\.git\hooks\pre-commit"
  Commit-It 'first'; Check 'author and line' { (Last '%an <%ae> %cn') -eq 'Sam Reader <sam@example.invalid> T' -and (Last '%B') -like "*$line*" }; Check 'the author is gone' { -not (Author-Text) }
  Put 'a.txt' "three`n"; Send-Key $h 0x74; Check 'changed again' { Has 'a.txt' }; Commit-It 'second'; Check 'only the line' { (Last '%an') -eq 'T' -and (Last '%B') -like "*$line*" }
  Close-Window; Check 'closed' { $p.HasExited }; Put 'a.txt' "four`n"; Start-Lite $R; Check 'list again' { Has 'a.txt' }
  # The known authors, filtered by the text
  Press $title; $d = Wait-Popup $title; $dialog = Get-Root $d; Check 'the sign-off is still on' { (Find 'Sign-off commit' $dialog).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq 'On' }
  Write-Author $dialog 'ann'; $names = { All (Is $A::ControlTypeProperty $Types::ListItem) $dialog | % { $_.Current.Name } }; Check 'one known author' { ((& $names) -join '|') -eq 'Ann Lee <ann@example.invalid>' }; Shot 'd-known' $d
  Press 'Ann Lee <ann@example.invalid>' $dialog; Press 'OK' $dialog; Check 'Ann is set' { (Author-Text) -like '*Ann Lee*' }; Press 'Remove Author'; Check 'removed' { -not (Author-Text) }
  Press $title; $d = Wait-Popup $title; $dialog = Get-Root $d; (Find 'Sign-off commit' $dialog).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Press 'OK' $dialog; Commit-It 'third'; Check 'no line' { (Last '%B') -notlike '*Signed-off*' }
  # Git keeps the author of a cherry-pick.
  G cherry-pick side; Send-Key $h 0x74; Check 'conflict' { Has 'Conflicts' }; Press $title; $d = Wait-Popup $title; $dialog = Get-Root $d; Check 'the field is off' { -not (Field $dialog 'Author').Current.IsEnabled }; Shot 'e-off' $d; Press 'Cancel' $dialog
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
