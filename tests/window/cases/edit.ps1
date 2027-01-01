param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
# The app can write the file at this moment.
function Disk($name) { try { [IO.File]::ReadAllText("$R\$name") } catch { "$_" } }
$base = (1..30 | % { "line $_`n" }) -join ''
Put 'a.txt' $base; Put 'b.txt' "b`n"; Put 'w.txt' "one`r`ntwo`r`n"; Put 'top.txt' "x1`nx2`nx3`n"; G add -A; G commit -qm base
$changed = $base.Replace('line 10', 'line TEN'); Put 'a.txt' $changed; Put 'b.txt' "bb`n"; Put 'w.txt' "one`r`n2`r`n"; Put 'top.txt' "x3`n"
function M($m, $x = 0, $l = 0, $pane = 1) { [S]::SendMessage($b[$pane], $m, [IntPtr]$x, [IntPtr]$l).ToInt64() }
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
function Open-It($name, $length) { Click-On $name; Check "open $name" { Panes; (M 2006) -eq $length -and (M 2140) -eq 0 } }
function Type-At($line, $text) { [void](M 2024 $line); Send-Text $b[1] $text }
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Open-It 'a.txt' $changed.Length
  Type-At 0 'zz'; Check 'saved after a pause' { (Disk 'a.txt') -eq "zz$changed" }; Check 'two blocks' { (Boxes) -match '^0\+ 9\+$' }; Shot 'a-typed'
  if ((M 2008) -ne 2) { Fail "the caret moved: $(M 2008)" }
  [void](M 2176); [void](M 2176); Check 'undo is saved too' { (Disk 'a.txt') -eq $changed }; Check 'one block' { (Boxes) -eq '9+' }
  # The last difference goes away, and comes back.
  [void](M 2160 (M 2167 9) (M 2136 9)); Send-Text $b[1] 'line 10'
  Check 'no difference' { (Disk 'a.txt') -eq $base -and -not (Has 'a.txt') }; if ((M 2006) -ne $base.Length) { Fail 'the editor is closed' }; Shot 'b-same'
  while (M 2174) { [void](M 2176) }; Check 'undo brings it back' { (Disk 'a.txt') -eq $changed -and (Has 'a.txt') }
  # Without a pause
  Type-At 0 'q1'; Open-It 'b.txt' 3; Check 'saved before another file' { (Disk 'a.txt') -eq "q1$changed" } 300
  Type-At 0 'q2'; Press 'File'; Check 'saved before the File view' { (Disk 'b.txt') -eq "q2bb`n" }; Check 'File has one text' { (M 2006 0 0 0) -eq 5 }
  Panes; if ((M 2140 0 0 0) -ne 1) { Fail 'File accepts text' }; Press 'Diff'; Check 'diff again' { (M 2006) -eq 5 -and (M 2140) -eq 0 }
  if ((M 2140 0 0 0) -ne 1) { Fail 'the left side accepts text' }
  # Enter writes the line end of the file.
  Open-It 'w.txt' 8; [void](M 2025 3); Send-Key $b[1] 0x0D; Check 'Windows line ends' { (Disk 'w.txt') -eq "one`r`n`r`n2`r`n" }
  # A gap above line 1 is below it here, so that no empty line gets into the file.
  Open-It 'top.txt' 3; Type-At 0 'y'; Check 'no extra line' { (Disk 'top.txt') -eq "yx3`n" }; Shot 'c-top'
  # Space types, and Ctrl+Space changes the check.
  Open-It 'b.txt' 5; [void](M 2025 0); Send-Text $b[1] ' '; Check 'a space' { (Disk 'b.txt') -eq " q2bb`n" }; Check 'box is on' { (Boxes) -eq '0+' }
  [void][S]::PostMessage($b[1], 7, $z, $z); [K]::Chord($b[1], 0x11, 0x20); Check 'Ctrl+Space' { (Boxes) -eq '0-' }; [K]::Chord($b[1], 0x11, 0x20); Check 'on again' { (Boxes) -eq '0+' }
  # Typing for longer than the pause
  [void](M 2025 0); $long = 'abcdefghij' * 20; foreach ($c in $long.ToCharArray()) { [void][S]::PostMessage($b[1], 0x102, [IntPtr][int]$c, [IntPtr]1); Start-Sleep -Milliseconds 15 }
  Check 'no character is lost' { (Disk 'b.txt') -eq "$long q2bb`n" }
  # A commit directly after an edit
  Set-Value 'Commit message' 'all'; Type-At 0 'c'; Press-Last 'Commit' 0; Check 'committed' { (G log -1 --format=%s) -eq 'all' }; Check 'with the edit' { (G show HEAD:b.txt) -eq "c$long q2bb" }
  Check 'idle' { (Find 'Pull').Current.IsEnabled }; Check 'the editor stays' { (M 2006) -eq $long.Length + 7 -and (M 2140) -eq 0 }
  Type-At 0 'd'; Check 'an edit after the commit' { Has 'b.txt' }; Shot 'd-after'
  # An edit of a checked block next to an unchecked one, and "Commit" before the automatic save. Invoke can take 2 s, so this is a mouse click.
  Put 'a.txt' "q1$changed".Replace("line 5`n", "line V`n").Replace("line 20`n", "line XX`n"); Send-Key $h 0x74; Check 'a is back' { Has 'a.txt' }; Click-On 'a.txt'; Check 'two blocks of a' { Panes; (Boxes) -match '^4\+ 19\+$' }
  [void](M 2024 19); [void][S]::PostMessage($b[1], 7, $z, $z); [K]::Chord($b[1], 0x11, 0x20); Check 'one is off' { (Boxes) -eq '4+ 19-' }
  Set-Value 'Commit message' 'no'; $at = Point-Of (All (Is $A::NameProperty 'Commit') | ? { $_.Current.ControlType -eq $Types::Button } | Select-Object -Last 1) 20; Type-At 4 'k'; 0x200, 0x201, 0x202 | % { [void][S]::PostMessage($h, $_, [IntPtr][int]($_ -eq 0x201), $at) }; Dialog 'The commit did not start' $null 'Close'; "said: $said"; Check 'the edited block is still checked' { (Boxes) -eq '4+ 19-' }; if ((G log -1 --format=%s) -ne 'all') { Fail 'there is a commit' }
  # The automatic save keeps the check too. A change by another program does not.
  Type-At 4 'k'; Check 'saved again' { (Disk 'a.txt') -match '(?m)^kkline V$' }; Start-Sleep 1; Check 'still checked' { (Boxes) -eq '4+ 19-' }
  Put 'a.txt' (Disk 'a.txt').Replace('kkline V', 'line W'); Send-Key $h 0x74; Check 'another program' { (Boxes) -eq '4- 19-' }
  # The file leaves the list and comes back without a check.
  Set-Value 'Commit message' ''; [void](M 2160 (M 2167 4) (M 2136 4)); Send-Text $b[1] 'line 5'; [void](M 2160 (M 2167 19) (M 2136 19)); Send-Text $b[1] 'line 20'; Check 'a has no change' { -not (Has 'a.txt') }
  Type-At 0 'm'; Check 'a has a change' { Has 'a.txt' }; Check 'still off' { (Boxes) -eq '0-' }; Click-On 'b.txt'; Start-Sleep 1; Panes
  Type-At 0 'e'; Close-Window; Check 'closed' { $p.HasExited }; Check 'saved before the close' { (Disk 'b.txt').StartsWith('edc') }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { if ($p.HasExited) { "failed: $script:bad" } else { Finish } }
