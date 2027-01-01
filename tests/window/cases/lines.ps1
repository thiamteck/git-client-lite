param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $words) { [IO.File]::WriteAllText("$R\$name", (($words -split ' ') -join "`n") + "`n") }
Put 'a.txt' 'top 1 2 3 mid d1 d2 d3 low end'; [IO.File]::WriteAllText("$R\n.txt", "one`ntwo"); G add -A; G commit -qm base
Put 'a.txt' 'top x y w mid low END'; [IO.File]::WriteAllText("$R\n.txt", "1`n2")
function M($m, $x = 0, $l = 0, $pane = 1) { [S]::SendMessage($b[$pane], $m, [IntPtr]$x, [IntPtr]$l).ToInt64() }
# The checkboxes of a pane, such as `1+ 2-`. The first line is 0.
function Boxes($pane = 1) { (0..((M 2154 0 0 $pane) - 1) | % { $k = M 2046 $_ 0 $pane; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
function Arrows { @(0..((M 2154) - 1) | ? { (M 2046 $_) -band 64 }).Count }
function Box-Click($pane, $line) { $x = (M 2243 0 0 $pane) + (M 2243 1 0 $pane) + [int]((M 2243 2 0 $pane) / 2); [S]::Click($b[$pane], $x, (M 2279 0 0 $pane) * ((M 2220 $line 0 $pane) - (M 2152 0 0 $pane)) + 6); Start-Sleep -Milliseconds 500 }
# Selects from the start of a line to the start of another one, and opens the menu with the key.
function Menu-At($pane, $from, $to) { [void](M 2160 (M 2167 $from 0 $pane) (M 2167 $to 0 $pane) $pane); [void][S]::PostMessage($b[$pane], 0x7B, $b[$pane], [IntPtr]-1); Wait-Popup 'Menu' }
function On($name, $menu) { (Find $name (Get-Root $menu)).Current.IsEnabled }
$split = 'Split Chunks and Include Selected Lines into Commit'
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Check 'three blocks' { Panes; (Boxes) -eq '1+ 4+ 6+' }
  # The selection ends at the start of line 3, so it has only line 2.
  $m = Menu-At 1 2 3; Shot 'a-menu' $m; if (-not (On $split $m) -or (On 'Join Lines' $m)) { Fail 'the entries for lines' }; Pick $split
  Check 'three rows' { (Boxes) -eq '1- 2+ 3- 4+ 6+' }; if ((Arrows) -ne 3) { Fail "arrows: $(Arrows)" }; Shot 'b-split'
  Box-Click 1 3; Check 'a click changes one row' { (Boxes) -eq '1- 2+ 3+ 4+ 6+' }; Box-Click 1 3
  # Deleted lines have their checkboxes on the left.
  [void](Menu-At 0 6 7); Pick $split; Check 'rows on the left' { (Boxes 0) -eq '5- 6+ 7-' -and (Boxes) -eq '1- 2+ 3- 6+' }; if ((Arrows) -ne 3) { Fail "arrows: $(Arrows)" }; Shot 'c-left'
  Box-Click 0 7; Check 'a click on the left' { (Boxes 0) -eq '5- 6+ 7+' }; Box-Click 0 7
  [void][S]::PostMessage($b[0], 7, $z, $z); [void](M 2024 5 0 0); Send-Key $b[0] 0x20; Check 'Space on the left' { (Boxes 0) -eq '5+ 6+ 7-' }; Send-Key $b[0] 0x20; Check 'Space again' { (Boxes 0) -eq '5- 6+ 7-' }
  # The last block becomes unchecked.
  Box-Click 1 6; Check 'the last block is off' { (Boxes) -eq '1- 2+ 3- 6-' }
  Set-Value 'Commit message' 'rows'; Press-Last 'Commit'; Check 'committed' { (G log -1 --format=%s) -eq 'rows' }; Check 'only the two rows' { (G show HEAD:a.txt) -eq 'top|1|y|3|mid|d1|d3|low|end' }
  if ([IO.File]::ReadAllText("$R\a.txt") -ne "top`nx`ny`nw`nmid`nlow`nEND`n") { Fail 'the file on the disk changed' }
  Check 'idle' { (Find 'Pull').Current.IsEnabled }; Check 'the other rows are open' { (Boxes) -match '^1- 3- 4- 6-$' }; "after the commit: $(Boxes)"
  # Join
  Put 'a.txt' 'top X Y W mid low END'; Send-Key $h 0x74; Check 'one block again' { (Boxes) -match '^1- 4- 6-$' }
  [void](Menu-At 1 1 2); Pick $split; Check 'split' { (Boxes) -eq '1+ 2- 3- 4- 6-' }; [void](Menu-At 1 2 3); Pick 'Join Lines'; Check 'joined' { (Boxes) -eq '1- 4- 6-' }
  # An edit in the block removes the split.
  [void](Menu-At 1 1 2); Pick $split; Check 'split again' { (Boxes) -eq '1+ 2- 3- 4- 6-' }; [void](M 2024 2); Send-Text $b[1] 'q'; Check 'the split is gone' { (Boxes) -eq '1- 4- 6-' }
  # A block without a last line end
  [IO.File]::WriteAllText("$R\n.txt", "3`n4"); Send-Key $h 0x74; Check 'n is in the list' { Has 'n.txt' }; Click-On 'n.txt'; Check 'n is open' { Panes; (M 2006) -eq 3 }; [void](Menu-At 1 0 1); Pick $split; Dialog 'The block cannot split' $null 'Close'; Check 'still one block' { (Boxes) -eq '0+' }
  # The commands for the text. The clipboard belongs to the user, so the test does not change it.
  $m = Menu-At 1 0 1; "right: $(('Undo', 'Redo', 'Cut', 'Copy', 'Paste', 'Select All' | % { "$_ $(On $_ $m)" }) -join ', ')"; if (-not (On 'Cut' $m) -or -not (On 'Copy' $m)) { Fail 'Cut and Copy' }; Pick 'Select All'; Check 'all is selected' { (Sel $b[1]) -eq '0-3' }
  $m = Menu-At 0 0 1; if ((On 'Cut' $m) -or (On 'Paste' $m) -or (On 'Undo' $m) -or -not (On 'Copy' $m)) { Fail 'the menu of a read-only side' }; Send-Key $m 0x1B
  [void](M 2025 0); Send-Text $b[1] 'u'; $m = Menu-At 1 0 0; Pick 'Undo'; Check 'Undo' { (M 2006) -eq 3 }; $m = Menu-At 1 0 0; Pick 'Redo'; Check 'Redo' { (M 2006) -eq 4 }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
