param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; $Bare = "$R.git"; $O = "$R-other"
git init -q --bare -b main $Bare; git init -q -b main $R
function C($dir, $f, $m) { [IO.File]::WriteAllText("$dir\$f", $m); git -C $dir add -A 2>$null; git -C $dir commit -qm $m }
C $R 'a.txt' 'base'; G remote add origin $Bare; G push -q -u origin main; git clone -q $Bare $O 2>$null
# Both sides get a new commit.
function Diverge($i) { git -C $O pull -q --no-rebase 2>$null; C $O "o$i.txt" "Other $i"; git -C $O push -q 2>$null; C $R "m$i.txt" "Mine $i" }
function Choice { (Get-Content "$env:APPDATA\git-client-lite\state.txt") -match '^combine=' -join '' }
function Right-Pull { Send-Click (Find 'Pull') 20 -Right }
function Merges { G rev-list --merges --count HEAD }
function Idle { (Find 'Pull').Current.IsEnabled }
$ask = 'Merge or rebase?'; $again = 'Do not ask again'
function Box { $d = Wait-Popup $ask; if ($d -ne $z) { (Find $again (Get-Root $d)).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep -Milliseconds 300 } }
try {
  Diverge 1; Start-Lite $R; Check 'log' { Has 'Mine 1' }
  Press 'Pull'; Box; Shot 'box' (Get-Popup $ask); Dialog $ask $null 'Cancel'; Check 'cancel stores nothing' { (Choice) -in '', 'combine=ask' } 1000
  Press 'Pull'; Box; Dialog $ask $null 'Rebase'; Check 'rebased' { (G log --format=%s) -eq 'Mine 1|Other 1|base' }; Check 'stored' { (Choice) -eq 'combine=rebase' }; Check 'idle' { Idle }
  Diverge 2; Press 'Pull'; Check 'no question, rebased' { (G log -2 --format=%s) -eq 'Mine 2|Mine 1' -and (G log --format=%s) -match 'Other 2' -and (Merges) -eq '0' }; if ((Get-Popup $ask) -ne $z) { Fail 'the window is there' }; Check 'idle' { Idle }
  Right-Pull; $m = Wait-Popup 'Menu'; Shot 'menu' $m; $t = Items; if ($t -notlike 'Ask Each Time*Merge*Rebase*' -or $t -notlike "*$([char]0x2713)*") { Fail "menu: $t" }; Pick 'Merge'; Check 'merge stored' { (Choice) -eq 'combine=merge' }
  Diverge 3; Press 'Pull'; Check 'merged' { (Merges) -eq '1' }; if ((Get-Popup $ask) -ne $z) { Fail 'the window is there' }; Check 'idle' { Idle }
  # A refused push uses the same choice.
  Diverge 4; Send-Key $h 0x74; Start-Sleep 1; Press 'Push'; $d = Wait-Popup 'Push Commits'; Press 'Push' (Get-Root $d); Check 'pushed again' { (Merges) -eq '2' -and (G ls-remote origin refs/heads/main).Substring(0, 40) -eq (G rev-parse HEAD) } 20000; Check 'idle' { Idle }
  Right-Pull; Pick 'Ask Each Time'; Check 'ask stored' { (Choice) -eq 'combine=ask' }
  Diverge 5; Press 'Pull'; Dialog $ask $null 'Merge'; Check 'merged without the box' { (Merges) -eq '3' }; Check 'still ask' { (Choice) -eq 'combine=ask' } 1000
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
