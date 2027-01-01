param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; New-Item -ItemType Directory $R | Out-Null
G init -q -b main; G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false; G config commit.gpgsign false
function Put($name, $lines) { [IO.File]::WriteAllText("$R\$name", (($lines -join "`n") + "`n")) }
$base = 1..30 | % { "line $_" }
Put 'a.txt' $base; Put 'b.txt' 'b'; Put 'c.txt' $base; G add -A; G commit -q -m base
# Blocks: deletion at the top, change in line 10, two new lines after line 20.
$script:now = @($base[1..8]) + 'line TEN-1' + $base[9..19] + 'new 1' + 'new 2' + $base[20..29]
Put 'a.txt' $now; Put 'b.txt' 'bb'
function M($m, $a = 0, $l = 0) { [S]::SendMessage($b[1], $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
function Box-Click($i) { $line = [int](((Boxes) -split ' ')[$i] -replace '[+-]'); M 2024 $line | Out-Null; $x = (M 2243 0) + (M 2243 1) + [int]((M 2243 2) / 2); $y = (M 2279 0) * ((M 2220 $line) - (M 2152)) + 6; [S]::Click($b[1], $x, $y); Start-Sleep -Milliseconds 500 }
function State($name) { $e = (Get-Root).FindAll($Scope::Descendants, (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))) | % { $v = $null; if ($_.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$v)) { "$($v.Current.ToggleState)" } } | Select-Object -First 1; $e }
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Start-Sleep 1; Panes
  "boxes: $(Boxes)"; Check 'three boxes' { @((Boxes) -split ' ').Count -eq 3 }; Check 'all on' { (Boxes) -notmatch '-' }; Shot 'a-all'
  "states: $(State 'a.txt') / $(State 'b.txt')"
  Box-Click 1; Check 'middle off' { (Boxes) -match '^\d+\+ \d+- \d+\+$' }; "states: $(State 'a.txt')"; Shot 'b-dash'
  Box-Click 0; Check 'top off' { (Boxes) -match '^\d+- \d+- \d+\+$' }
  # Another program adds a line at the end. The choice stays, and the new block is off.
  $script:now += 'tail'; Put 'a.txt' $now; Send-Key $h 0x74; Check 'four boxes, choice stays' { (Boxes) -match '^\d+- \d+- \d+\+ \d+-$' }; Shot 'c-after-edit'
  Click-On 'b.txt'; Start-Sleep 1; "boxes of b: $(Boxes)"; Click-On 'a.txt'; Check 'choice after another file' { (Boxes) -match '^\d+- \d+- \d+\+ \d+-$' }
  Type-Field 'Commit message' 'part'; Press-Last 'Commit'; Check 'committed' { (G log -1 --format=%s) -eq 'part' }
  $want = (@($base[0..19]) + 'new 1' + 'new 2' + $base[20..29]) -join '|'; Check 'only the checked block' { (G show HEAD:a.txt) -eq $want }; "b: $(G show HEAD:b.txt)"
  Check 'three blocks left' { @((Boxes) -split ' ').Count -eq 3 }; "after commit: $(Boxes)"; Shot 'd-committed'; Check 'the file on the disk is the same' { [IO.File]::ReadAllText("$R\a.txt") -eq (($now -join "`n") + "`n") }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
