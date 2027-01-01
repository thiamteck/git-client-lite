param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $lines) { [IO.File]::WriteAllText("$R\$name", (($lines -join "`r`n") + "`r`n")) }
function Disk { try { [IO.File]::ReadAllText("$R\a.txt").TrimEnd("`r`n").Replace("`r`n", '|') } catch { "$_" } }
$base = 1..40 | % { "line $_" }; Put 'a.txt' $base; G add -A; G commit -qm 'base'
# Line 1 and line 5 changed, lines 10 and 11 are gone, and two lines are new.
$now = @('first') + $base[1..3] + 'five' + $base[5..8] + $base[11..14] + 'new 1' + 'new 2' + $base[15..39]; Put 'a.txt' $now; $text = $now -join '|'
function M($m, $x = 0, $l = 0, $pane = 1) { [S]::SendMessage($b[$pane], $m, [IntPtr]$x, [IntPtr]$l).ToInt64() }
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
# The old lines below each line: the line, the size of the text, and the number of lines. In two columns, a gap has one space for each line.
function Old { (0..((M 2154) - 1) | % { $n = M 2546 $_; if ($n) { "$($_):$(M 2541 $_)/$n" } }) -join ' ' }
function Is-One { -not [U]::IsWindowVisible($b[0]) -and [U]::IsWindowVisible($b[1]) }
function Margin($m, $line) { $x = (0..($m - 1) | % { M 2243 $_ } | Measure-Object -Sum).Sum + [int]((M 2243 $m) / 2); [S]::Click($b[1], $x, (M 2279 0) * ((M 2220 $line) - (M 2152)) + 6); Start-Sleep -Milliseconds 500 }
function Menu-At($from, $to) { [void](M 2160 (M 2167 $from) (M 2167 $to)); [void][S]::PostMessage($b[1], 0x7B, $b[1], [IntPtr]-1); Wait-Popup 'Menu' }
# Counts the points of the picture with a color.
function Points($name, $rgb) { Shot $name; $i = [Drawing.Bitmap]::FromFile("$Out\$name.png"); $n = 0; for ($y = 0; $y -lt $i.Height; $y += 3) { for ($x = 0; $x -lt $i.Width; $x += 5) { if (($i.GetPixel($x, $y).ToArgb() -band 0xffffff) -eq $rgb) { $n++ } } }; $i.Dispose(); $n }
$one = '0:6/1 3:6/1 8:15/2'
try { Set-Size 1100 760 150
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Check 'two columns first' { Panes; (Boxes) -eq '0+ 4+ 8+ 13+' -and [U]::IsWindowVisible($b[0]) }; Shot 'a-two'
  [void](M 2024 20); Press 'One Column'; Check 'the old lines' { (Old) -eq $one }; "old: $(Old)"; Check 'one pane' { Is-One }; if ((Line $b[1]) -ne 20) { Fail "the caret moved: $(Line $b[1])" }; if ((Boxes) -ne '0+ 4+ 8+ 13+') { Fail "boxes: $(Boxes)" }
  $n = Points 'b-one' 0x484a4a; "gray points: $n"; if ($n -lt 500) { Fail 'the old lines are not gray' }

  # F7 stops once at each block, and Ctrl+Space works at the same place.
  [void](M 2024 0); [void][S]::PostMessage($b[1], 7, $z, $z); $at = @(); 1..4 | % { if ($_ -gt 1) { Send-Key $b[1] 0x76 }; [K]::Chord($b[1], 0x11, 0x20); Start-Sleep -Milliseconds 400; $at += Boxes }; "after F7: $($at -join ' | ')"
  if (($at -join ' | ') -ne '0- 4+ 8+ 13+ | 0- 4- 8+ 13+ | 0- 4- 8- 13+ | 0- 4- 8- 13-') { Fail 'F7 and Ctrl+Space' }
  Margin 2 8; Check 'the checkbox of the deleted block' { (Boxes) -eq '0- 4- 8+ 13-' }

  # An edit directly below and directly above an old line.
  [void](M 2024 4); Send-Text $b[1] 'below'; Send-Key $b[1] 0x0D; [void](M 2025 (M 2136 3)); Send-Key $b[1] 0x0D; Send-Text $b[1] 'above'
  $typed = (@($now[0..3]) + 'above' + 'below' + $now[4..39]) -join '|'; Check 'the edit is saved' { (Disk) -eq $typed }; "disk: $((Disk).Substring(0, 60))"
  if (([IO.File]::ReadAllText("$R\a.txt") -replace "`r`n", '') -match "[`r`n]") { Fail 'a line end changed' }; Check 'the old lines moved' { (Old) -eq '0:6/1 3:6/1 10:15/2' }; "old: $(Old)"; Shot 'c-typed'
  while (M 2174) { [void](M 2176) }; Check 'undo' { (Disk) -eq $text -and (Old) -eq $one }
  [void](M 2024 0); Send-Text $b[1] 'x'; Check 'edit in line 1' { (Disk) -eq "x$text" }; [void](M 2645 0 (M 2167 1)); Check 'without line 1' { (Disk) -eq $text.Substring(6) -and (Old) -eq '0:6/1 2:6/1 7:15/2' }; "old: $(Old)"; while (M 2174) { [void](M 2176) }; Check 'undo of line 1' { (Disk) -eq $text -and (Old) -eq $one }

  # The button during an edit that is not saved
  [void](M 2024 20); Send-Text $b[1] 'q'; Press 'One Column' (Get-Root); Check 'two columns with the edit' { [U]::IsWindowVisible($b[0]) -and (M 2174) -and (Disk) -match 'qline' }; [void](M 2176); Check 'undo after the button' { (Disk) -eq $text }
  Press 'One Column'; Check 'one column again' { (Is-One) -and (Old) -eq $one }
  $lock = [IO.File]::Open("$R\a.txt", 'Open', 'Read', 'Read'); [void](M 2024 20); Send-Text $b[1] 'w'; Press 'One Column'; Dialog 'The edit was not saved' $null 'Cancel'; Start-Sleep 1
  # The automatic save can ask before the button does.
  if ((Get-Popup 'The edit was not saved') -ne $z) { Dialog 'The edit was not saved' $null 'Cancel'; Start-Sleep -Milliseconds 500 }; if (-not (Is-One)) { Fail 'the view changed without a save' }; $lock.Close(); [void](M 2176); Start-Sleep 2; Check 'the same text' { (Disk) -eq $text }

  # One block changes, and its neighbors do not.
  Margin 3 8; Dialog 'Revert this block?' $null 'Revert'; Check 'the deleted lines are back' { (Disk) -eq ((@($now[0..8]) + 'line 10' + 'line 11' + $now[9..39]) -join '|') -and (Old) -eq '0:6/1 3:6/1' }; Put 'a.txt' $now; Send-Key $h 0x74; Check 'changed again' { (Old) -eq $one }

  # A split block needs two columns.
  [void](Menu-At 13 14); Pick 'Split Chunks and Include Selected Lines into Commit'; Check 'two columns for a split block' { [U]::IsWindowVisible($b[0]) -and (Boxes) -match '13\S 14\S$' -and (Find 'Two columns: a block is split') }; Check 'the button is off' { -not (Find 'One Column').Current.IsEnabled }; Shot 'd-split'
  [void](Menu-At 13 14); Pick 'Join Lines'; Check 'one column after the join' { (Is-One) -and (Old) -eq $one -and (Find 'One Column').Current.IsEnabled }

  # "File" has no old lines, and Ignore Spaces works.
  Press 'File'; Check 'File' { [U]::IsWindowVisible($b[0]) -and (M 2546 0 0 0) -eq 0 }; Press 'Diff'; Check 'Diff' { (Is-One) -and (Old) -eq $one }
  Press 'Ignore Spaces'; Check 'ignore spaces' { (Is-One) -and (Old) -eq $one -and -not (Boxes) }; Press 'Ignore Spaces'; Check 'boxes again' { (Boxes) -match '^0' }

  # In a commit, nobody can type, so the old lines of line 1 are above it.
  G commit -qam 'change'; Send-Key $h 0x74; Check 'commit' { Has 'change' }; Click-On 'change'; Check 'its file' { Has 'a.txt' }; Start-Sleep 1; Mod-Click 'a.txt'; Check 'a commit' { (Is-One) -and (Old) -eq '0:6/1 4:6/1 9:15/2' }; "old: $(Old)"; Shot 'e-commit'
  [void](M 2024 30); Press 'One Column'; Check 'two columns in a commit' { [U]::IsWindowVisible($b[0]) }; "line: $(Line $b[1])"; # One column has an empty line at the top here.
  if ((Line $b[1]) -ne 29) { Fail 'the line in a commit' }; Press 'One Column'; Check 'back' { Is-One }

  Close-Window; [void]$p.WaitForExit(5000); if ((Get-Content "$env:APPDATA\git-client-lite\state.txt") -notcontains 'one_column=true') { Fail 'remembered' }
  (Get-Content "$env:APPDATA\git-client-lite\state.txt") -replace 'theme=.*', 'theme=light' | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  Put 'a.txt' (@('second') + $now[1..39]); Start-Lite $R; Check 'list again' { Has 'a.txt' }; Click-On 'a.txt'; Check 'still one column' { Panes; (Is-One) -and (Old) -eq '0:5/1' }; $n = Points 'f-light' 0xdcdcdc; "gray points: $n"; if ($n -lt 100) { Fail 'the light color' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
