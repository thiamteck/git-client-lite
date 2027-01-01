param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false; G config commit.gpgsign false
function Put($name, $lines) { $f = "$R\$name"; New-Item -ItemType Directory -Force (Split-Path $f) | Out-Null; [IO.File]::WriteAllText($f, (($lines -join "`n") + "`n")) }
$base = 1..30 | % { "line $_" }
Put 'a.txt' $base; G add -A; G commit -qm 'First message'; Put 'b.txt' 'b'; G add -A; G commit -qm 'Second message' -m 'With a body'
# Two changes of spaces, one new empty line, and one real change.
Put 'a.txt' (@($base[0..3]) + '    line 5' + @($base[5..9]) + '' + @($base[10..18]) + 'line  TWENTY' + @($base[20..28]) + "line`t30")
Put 'out/x/one.log' '1'; Put 'out/two.log' '2'; Put 'note [1].txt' 'n'; Put 'keep/z.log' 'z'; [IO.File]::WriteAllText("$R\keep\.gitignore", "!z.log`n")
function M($m, $a = 0, $l = 0) { [S]::SendMessage($b[1], $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
function Marks { (0..((M 2154) - 1) | % { if ((M 2046 $_) -band 15) { "$_" } }) -join ' ' }
function Box-Click($i) { $line = [int](((Boxes) -split ' ')[$i] -replace '[+-]'); M 2024 $line | Out-Null; $x = (M 2243 0) + (M 2243 1) + [int]((M 2243 2) / 2); $y = (M 2279 0) * ((M 2220 $line) - (M 2152)) + 6; [S]::Click($b[1], $x, $y); Start-Sleep -Milliseconds 500 }
function Shown { G status --porcelain -uall }
$env:APPDATA | Out-Null; "width=1200`nheight=1000`nlog_open=false`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Shot 'start'; Click-On 'a.txt'; Start-Sleep 1; Panes
  "boxes: $(Boxes), marks: $(Marks)"; Check 'four boxes' { @((Boxes) -split ' ').Count -eq 4 }; Box-Click 0; $before = Boxes; "chosen: $before"; Shot 'all'
  Press 'Ignore Spaces'; Check 'one change, no box' { (@((Marks) -split ' ').Count -eq 1) -and -not (Boxes) }; "marks: $(Marks)"; Start-Sleep -Milliseconds 500; Shot 'ignore'
  Send-Key $h 0x74; Start-Sleep 1; Press 'Ignore Spaces'; Check 'choice stays' { (Boxes) -eq $before }
  Press 'Commit Message History'; "messages: $(Items)"; Shot 'history' (Get-Popup 'Menu'); Pick 'Second message'; Check 'message' { (Get-Value 'Commit message') -match '^Second message\s+With a body$' }; Shot 'message'
  Press 'Ignore Spaces'; Start-Sleep 1; Press-Last 'Commit'; Check 'committed' { (G log --format=%s) -eq 'Second message|Second message|First message' }
  "left out: $(G diff --stat)"; Check 'only the box that was off stays open' { (G diff -U0) -match '\+    line 5' -and (G diff -U0) -notmatch 'TWENTY' }
  Right-Ref 'out'; "folder menu: $(Items)"; Shot 'folder' (Get-Popup 'Menu'); Pick 'Add to .gitignore'; Check 'folder ignored' { (Shown) -notmatch 'out/' }
  Start-Sleep 1; Right-Ref 'note [1].txt'; "file menu: $(Items)"; Pick 'Add to .git/info/exclude'; Check 'file ignored' { (Shown) -notmatch 'note' }; "shown: $(Shown)"
  "gitignore: $((Get-Content "$R\.gitignore") -join '|'), exclude: $((Get-Content "$R\.git\info\exclude") -join '|')"
  Start-Sleep 1; Right-Ref 'z.log'; Pick 'Add to .gitignore'; Dialog 'Git does not ignore all of these files' $null 'Close'; "said: $said"; Shot 'end'
  Right-Ref 'a.txt'; "tracked menu: $(Items)"; Send-Key (Get-Popup 'Menu') 0x1B
  Close-Window; [void]$p.WaitForExit(5000); Check 'the choice is saved' { (Get-Content "$env:APPDATA\git-client-lite\state.txt") -contains 'ignore_spaces=true' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
