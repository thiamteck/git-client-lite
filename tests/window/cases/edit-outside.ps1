param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
Set-Size 1150 720
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
# The app can write the file at this moment.
function Disk($name) { try { [IO.File]::ReadAllText("$R\$name") } catch { "$_" } }
foreach ($n in 'a', 'b', 'c', 'd', 'e') { Put "$n.txt" "one`n" }; G add -A; G commit -qm base
G switch -qc side; Put 'e.txt' "side`n"; G commit -qam side; G switch -q main; Put 'e.txt' "main`n"; G commit -qam main
foreach ($n in 'a', 'b', 'c', 'd') { Put "$n.txt" "two $n`n" }
function M($m, $x = 0, $l = 0) { [S]::SendMessage($b[1], $m, [IntPtr]$x, [IntPtr]$l).ToInt64() }
function Open-It($name) { Click-On $name; Check "open $name" { Panes; (M 2006) -eq 6 -and (M 2140) -eq 0 } }
function Type-It($text) { [void](M 2025 0); Send-Text $b[1] $text }
# A field has the same name as its label.
function Fill($root, $name, $text) { $e = All (Is $A::NameProperty $name) $root | ? { $_.Current.ControlType -eq $Types::Edit } | Select-Object -First 1; $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 300 }
function Not-Saved { [bool]((Texts2) -match 'Not saved') }
$replace = 'Replace the file on disk?'; $failed = 'The edit was not saved'
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Open-It 'a.txt'
  Put 'a.txt' "other`n"; Type-It 'x'; $d = Wait-Popup $replace; Shot 'a-question' $d; Dialog $replace $null 'Cancel'
  Start-Sleep 2; if ((Get-Popup $replace) -ne $z) { Fail 'it asks again' }; Check 'not saved' { Not-Saved }; Check 'both texts stay' { (Disk 'a.txt') -eq "other`n" -and (M 2006) -eq 7 } 500; Shot 'b-not-saved'
  Type-It 'y'; Start-Sleep 2; if ((Get-Popup $replace) -ne $z) { Fail 'it asks after a key' }
  # An action that does not start because of the edit changes nothing, and it is not an error.
  Press 'Ignore Spaces'; Dialog $replace $null 'Cancel'
  Press 'Repository'; Pick 'Clone...'; $c = Get-Root (Wait-Popup 'Clone Repository'); Fill $c 'URL' $R.Replace('\', '/'); Fill $c 'Parent folder' $Out; Fill $c 'New folder' 'copy'; Press 'Clone' $c; Dialog $replace $null 'Cancel'
  Start-Sleep 1; if ((Get-Popup 'Clone failed') -ne $z) { Fail 'Clone failed after Cancel'; Dialog 'Clone failed' $null 'Close' }; $d = Wait-Popup 'Clone Repository'; Check 'the values of the clone stay' { (Texts $d) -contains 'copy' }; Press 'Cancel' (Get-Root $d); if (Test-Path "$Out\copy") { Fail 'there is a clone' }
  Click-On 'b.txt'; Dialog $replace $null 'Cancel'; Start-Sleep 1; if ((M 2006) -ne 8) { Fail 'another file is open' }
  Click-On 'b.txt'; Dialog $replace $null 'Replace'; Check 'replaced' { (Disk 'a.txt') -eq "yxtwo a`n" }; Check 'b is open' { (M 2006) -eq 6 -and -not (Not-Saved) }
  Put 'b.txt' "another`n"; Type-It 'x'; Dialog $replace $null 'Load from Disk'; Check 'loaded' { (M 2006) -eq 8 -and (M 2140) -eq 0 }; [void](M 2176); Start-Sleep 2; if ((M 2006) -ne 8 -or (Disk 'b.txt') -ne "another`n") { Fail 'Undo brings the old text back' }
  # A locked file
  Open-It 'c.txt'; $lock = [IO.File]::Open("$R\c.txt", 'Open', 'Read', 'Read'); Type-It 'x'; $d = Wait-Popup $failed; Shot 'c-locked' $d; Dialog $failed $null 'Cancel'; Check 'locked' { Not-Saved }
  Type-It 'y'; Start-Sleep 3; if ((Get-Popup $failed) -ne $z) { Fail 'it shows the reason again' }; $lock.Close(); Check 'saved after the lock' { (Disk 'c.txt') -eq "yxtwo c`n" -and -not (Not-Saved) }
  # A deleted file
  Open-It 'd.txt'; [IO.File]::Delete("$R\d.txt"); Type-It 'x'; $d = Wait-Popup $failed; if (Find 'Replace' (Get-Root $d)) { Fail 'Replace for a deleted file' }; Dialog $failed $null 'Cancel'
  Click-On 'c.txt'; Dialog $failed $null 'Discard My Edit'; Check 'c is open' { (M 2006) -eq 8 }; if (Test-Path "$R\d.txt") { Fail 'the file is back' }
  # A merge in a terminal
  Put 'e.txt' "main 2`n"; G commit -qm more -- e.txt; Put 'e.txt' "main 3`n"; Send-Key $h 0x74; Check 'e is in the list' { Has 'e.txt' }; Click-On 'e.txt'; Check 'e is open' { (M 2006) -eq 7 -and (M 2140) -eq 0 }
  Put 'e.txt' "main 2`n"; G stash -q -- a.txt b.txt c.txt d.txt; G merge side; $markers = Disk 'e.txt'; if ($markers -notmatch '<<<<') { Fail 'no conflict' }
  Type-It 'x'; Dialog $failed $null 'Cancel'; if ((Disk 'e.txt') -ne $markers) { Fail 'the markers are gone' }
  Close-Window; Dialog $failed $null 'Cancel'; Start-Sleep 1; if ($p.HasExited) { Fail 'the app closed' }; Close-Window; Dialog $failed $null 'Discard My Edit'; Check 'closed' { $p.HasExited }; Check 'Ignore Spaces is off' { (Get-Content "$env:APPDATA\git-client-lite\state.txt") -contains 'ignore_spaces=false' }; if ((Disk 'e.txt') -ne $markers) { Fail 'the markers are gone' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { if ($p.HasExited) { "failed: $script:bad" } else { Finish } }
