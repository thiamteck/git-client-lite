param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 640 60
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $words) { [IO.File]::WriteAllText("$R\$name", (($words -split ' ') -join "`n") + "`n") }
function Disk($name = 'a.txt') { ([IO.File]::ReadAllText("$R\$name")).TrimEnd("`n") -replace "`n", ' ' }
Put 'a.txt' '1 2 3 4 5 6 7 8 9'; Put 'b.txt' '1 2 3 4 5'; G add -A; G commit -qm base
Put 'a.txt' '1 X 3 4 Y 6 7 Z 9'
function M($m, $x = 0, $l = 0, $pane = 1) { [S]::SendMessage($b[$pane], $m, [IntPtr]$x, [IntPtr]$l).ToInt64() }
# The checkboxes of the right pane, such as `1+ 2-`, and the gray lines, such as `3g`. The first line is 0.
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" }; if ($k -band 128) { "${_}g" } }) -join ' ' }
# The editor has the text on the disk. Without this, a check could accept the old state.
function Loaded($name = 'a.txt') { (M 2006) -eq (Get-Item "$R\$name").Length }
function Arrows { @(0..((M 2154) - 1) | ? { (M 2046 $_) -band 64 }).Count }
function Box-Click($line) { $x = (M 2243 0) + (M 2243 1) + [int]((M 2243 2) / 2); [S]::Click($b[1], $x, (M 2279 0) * ((M 2220 $line) - (M 2152)) + 6); Start-Sleep -Milliseconds 500 }
function Arrow-Click($line) { $x = (M 2243 0) + (M 2243 1) + (M 2243 2) + [int]((M 2243 3) / 2); [S]::Click($b[1], $x, (M 2279 0) * ((M 2220 $line) - (M 2152)) + 6); Start-Sleep -Milliseconds 500 }
function Move-Line($line) { [void](M 2160 (M 2167 $line) (M 2167 $line)); [void][S]::PostMessage($b[1], 0x7B, $b[1], [IntPtr]-1); Pick 'Move to Another Changelist...' }
function Create($name) { Pick 'New Changelist...'; $d = Wait-Popup 'New Changelist'; (Get-Root $d).FindFirst($Scope::Descendants, (Is $A::ControlTypeProperty $Types::Edit)).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($name); Press 'Create' (Get-Root $d) }
# The rows of the tab, with the text beside the name
function Files { @(All (Is $A::ControlTypeProperty $Types::ListItem) | ? { $_.Current.Name -like '*.txt' }) }
function Open-Row($i) { Send-Click (Files)[$i] 200; Start-Sleep -Milliseconds 300 }
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Check 'three blocks' { Panes; (Boxes) -eq '1+ 4+ 7+' }
  Move-Line 4; Create 'Cleanup'; Check 'two rows' { (Files).Count -eq 2 }; Check 'the view has the first list' { (Boxes) -eq '1+ 4g 7+' }; if ((Arrows) -ne 2) { Fail "arrows: $(Arrows)" }; Shot 'a-two-rows'
  Open-Row 1; Check 'the other list' { (Boxes) -eq '1g 4- 7g' }; Shot 'b-other';
  # An edit in the app, and one in another program
  [void](M 2024 4); Send-Text $b[1] 'q'; Check 'saved' { (Disk) -eq '1 X 3 4 qY 6 7 Z 9' }; Check 'still in Cleanup' { (Boxes) -eq '1g 4- 7g' -and (Files).Count -eq 2 }
  Put 'a.txt' '1 X 3 4 other 6 7 Z 9'; Send-Key $h 0x74; Check 'another program' { (Loaded) -and (Boxes) -eq '1g 4- 7g' -and (Files).Count -eq 2 }
  # A new block goes to the active list and is not checked.
  Open-Row 0; Put 'a.txt' '1 X 3 4 other 6 7 Z 9 new'; Send-Key $h 0x74; Check 'a new block' { (Loaded) -and (Boxes) -match '^1\S 4g 7\S 9-$' -and (Files).Count -eq 2 }; "after the new block: $(Boxes)"
  Put 'a.txt' '1 X 3 4 other 6 7 Z 9'; Send-Key $h 0x74; Check 'without the new block' { (Loaded) -and (Boxes) -match '^1\S 4g 7\S$' }; if ((Boxes) -match '1-') { Box-Click 1 }; if ((Boxes) -match '7-') { Box-Click 7 }; Check 'both are checked' { (Boxes) -eq '1+ 4g 7+' }
  Set-Value 'Commit message' 'first'; Press-Last 'Commit' 0; Check 'committed' { (G log -1 --format=%s) -eq 'first' }; Check 'only the blocks of Changes' { (G show HEAD:a.txt) -eq '1|X|3|4|5|6|7|Z|9' }; Check 'the disk is the same' { (Disk) -eq '1 X 3 4 other 6 7 Z 9' }
  Check 'one row' { (Files).Count -eq 1 -and (Boxes) -eq '4-' }; Shot 'c-committed'
  # Revert of one row
  Put 'a.txt' '1 A 3 4 B 6 7 C 9'; Send-Key $h 0x74; Check 'three blocks again' { (Loaded) -and (Boxes) -match '^1\S 4\S 7\S$' }; Move-Line 4; Pick 'Changes'; Check 'two rows again' { (Files).Count -eq 2 }
  Send-Click (Files)[1] 200 -Right; Pick 'Revert...'; Dialog 'Revert the changes?' $null 'Revert'; if ($said -notmatch 'only the changes in the changelist') { Fail "the question: $said" }; Check 'the other row stays' { (Disk) -eq '1 A 3 4 X 6 7 C 9' -or (Disk) -eq '1 X 3 4 B 6 7 Z 9' }; "disk: $(Disk)"; Check 'one row after the revert' { (Files).Count -eq 1 }
  # Two blocks of two lists become one.
  Put 'b.txt' '1 X 3 Y 5'; G checkout -q -- a.txt; Send-Key $h 0x74; Check 'b' { Has 'b.txt' }; Click-On 'b.txt'; Check 'two blocks' { Panes; (Boxes) -match '^1\S 3\S$' }; Move-Line 3; Pick 'Cleanup'; Check 'b in two lists' { (Files).Count -eq 2 }
  [void](M 2024 2); Send-Text $b[1] 'q'; Check 'one block' { (Files).Count -eq 1 -and (Boxes) -match '^1-$' }; Check 'a message' { (Texts2) -match 'joined' }; Shot 'd-joined'
  Arrow-Click 1; Dialog 'Revert this block?' $null 'Revert'; Check 'the arrow works' { (Disk 'b.txt') -eq '1 2 3 4 5' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
