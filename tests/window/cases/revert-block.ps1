param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; New-Item -ItemType Directory $R | Out-Null
G init -q -b main; G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false; G config commit.gpgsign false
function Put($name, $lines) { [IO.File]::WriteAllText("$R\$name", (($lines -join "`n") + "`n")) }
function Disk { ([IO.File]::ReadAllText("$R\a.txt")).TrimEnd("`n") -replace "`n", '|' }
$base = 1..30 | % { "line $_" }; Put 'a.txt' $base; G add -A; G commit -q -m base
$now = @($base[1..8]) + 'TEN' + $base[10..19] + 'new 1' + 'new 2' + $base[20..29]; Put 'a.txt' $now
$back = (@($base[1..19]) + 'new 1' + 'new 2' + $base[20..29]) -join '|'
function M($m, $a = 0, $l = 0, $w = $b[1]) { [S]::SendMessage($w, $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
function Arrow-Click($i) { $line = [int](((Boxes) -split ' ')[$i] -replace '[+-]'); M 2024 $line | Out-Null; $x = (M 2243 0) + (M 2243 1) + (M 2243 2) + [int]((M 2243 3) / 2); $y = (M 2279 0) * ((M 2220 $line) - (M 2152)) + 6; [S]::Click($b[1], $x, $y); Start-Sleep -Milliseconds 500 }
function Text-Click($side, $line) { $w = $b[$side]; $x = (0..4 | % { M 2243 $_ 0 $w } | Measure-Object -Sum).Sum + 40; $y = (M 2279 0 0 $w) * ((M 2220 $line 0 $w) - (M 2152 0 0 $w)) + 6; [S]::Click($w, $x, $y); Start-Sleep -Milliseconds 400 }
function Ends($what, $button) { Dialog $what '' $button; Start-Sleep -Milliseconds 700 }
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Start-Sleep 1; Panes; Check 'three boxes' { @((Boxes) -split ' ').Count -eq 3 }; Check 'an arrow' { (M 2243 3) -gt 5 }; Shot 'a-arrow'
  # Space at the caret: in the block, in another line, and in the deleted line on the left side.
  Text-Click 1 8; [K]::Chord($b[1], 0x11, 0x20); Check 'space in the block' { (Boxes) -match '^\d+\+ \d+- \d+\+$' }
  Send-Key $b[1] 0x28; Send-Key $b[1] 0x28; [K]::Chord($b[1], 0x11, 0x20); Start-Sleep -Milliseconds 300; Check 'space after two times down' { (Boxes) -match '^\d+\+ \d+- \d+\+$' }
  Text-Click 0 0; Send-Key $b[0] 0x20; Check 'space on the left' { (Boxes) -match '^\d+- \d+- \d+\+$' }
  # F7 goes to the new lines, where the left side has a gap. Space works there too.
  Send-Key $b[0] 0x76; Send-Key $b[0] 0x76; Send-Key $b[0] 0x20; Check 'space after F7' { (Boxes) -match '^\d+- \d+- \d+-$' }
  Click-On 'a.txt'; Send-Key $b[0] 0x20; Send-Key $b[0] 0x20
  $before = Disk; Arrow-Click 1; Shot 'b-question'; Ends 'Revert this block?' 'Cancel'; "said: $said"; Check 'cancel keeps the file' { (Disk) -eq $before }
  Arrow-Click 1; [void](Until { (Get-Popup 'Revert this block?') -ne $z }); Put 'a.txt' (@('top') + $now); $moved = Disk; Ends 'Revert this block?' 'Revert'
  Check 'error' { (Get-Popup 'Revert failed') -ne $z }; Ends 'Revert failed' 'Close'; "said: $said"; Check 'changed file is the same' { (Disk) -eq $moved }
  Put 'a.txt' $now; Send-Key $h 0x74; Start-Sleep 1; "boxes: $(Boxes)"; Arrow-Click 1; Ends 'Revert this block?' 'Revert'; Check 'only the middle block' { (Disk) -eq $back }; Check 'two boxes' { @((Boxes) -split ' ').Count -eq 2 }; Shot 'c-reverted'
  # The user types while the app loads the reverted text. Invoke can take 2 s, so this is a mouse click.
  Arrow-Click 0; $d = Wait-Popup 'Revert this block?'; $at = Point-Of (Find 'Revert' (Get-Root $d)) 20 $d; $old = Disk; 0x200, 0x201, 0x202 | % { [void][S]::PostMessage($d, $_, [IntPtr][int]($_ -eq 0x201), $at) }
  while ((Disk) -eq $old) { Start-Sleep -Milliseconds 2 }; $new = Disk; 1..150 | % { [void][S]::PostMessage($b[1], 0x102, [IntPtr]120, [IntPtr]1); Start-Sleep -Milliseconds 10 }; Start-Sleep 2
  if ((Get-Popup 'Replace the file on disk?') -ne $z) { Fail 'a question about another program' }; Check 'the keys after the load are saved' { (Disk) -match 'x' -and (Disk).Replace('x', '') -eq $new }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
