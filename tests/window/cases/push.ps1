param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; $Bare = "$R.git"; $O = "$R-other"
git init -q --bare -b main $Bare; git init -q -b main $R
function Setup($dir) { git -C $dir config user.name T; git -C $dir config user.email t@example.invalid; git -C $dir config core.autocrlf false; git -C $dir config commit.gpgsign false }
Setup $R; function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
function C($f, $t, $m) { W $f $t; G add -A; G commit -qm $m }
C 'a.txt' "1`n" 'base'; G remote add origin $Bare; G push -q -u origin main; G switch -qc topic
C 'b.txt' "b`n" 'Add b'; C 'a.txt' "2`n" 'Change a'
function W1 { Get-Popup 'Push Commits' }
function In-Push { if ((W1) -eq $z) { @() } else { Texts2 (Get-Root (W1)) } }
function On($name) { $e = Find $name (Get-Root (W1)); if ($e) { $e.Current.IsEnabled } }
try {
  Start-Lite $R; Check 'log' { Has 'Change a' }
  Press 'Push'; Check 'window' { (In-Push) -contains 'Change a' }; Check 'files' { (In-Push) -contains 'a.txt' }; "texts: $((In-Push) -join ' | ')"
  Check 'new branch' { ((In-Push) -join ' ') -match 'topic . origin/topic \(new branch\)' }; "force: $(On 'Force Push...'), push: $(On 'Push')"
  Shot 'w-push' (W1); Press 'a.txt' (Get-Root (W1)); Check 'diff in the main window' { ((Texts2) -join ' ') -match 'a.txt \(' }; Shot 'w-main'
  Press 'Cancel' (Get-Root (W1)); Check 'closed' { (W1) -eq $z }; "remote: $(G ls-remote origin refs/heads/topic)"
  Press 'Push'; Check 'window again' { (In-Push) -contains 'Change a' }; Press 'Push' (Get-Root (W1)); Check 'pushed' { (G rev-parse origin/topic) -eq (G rev-parse HEAD) }
  G commit -q --amend -m 'Better text'; Send-Key $h 0x74; Start-Sleep 1; Press 'Push'; Check 'warning' { ((In-Push) -join ' ') -match 'use a force push' }; Check 'force is on' { On 'Force Push...' }; Shot 'w-force' (W1)
  Press 'Force Push...' (Get-Root (W1)); Check 'question' { (Get-Popup 'Force push to origin/topic?') -ne $z }; Shot 'w-ask' (Get-Popup 'Force push to origin/topic?'); Dialog 'Force push to origin/topic?' $null 'Cancel'; "said: $said"
  Check 'back in the window' { (In-Push) -contains 'Better text' }; Press 'Force Push...' (Get-Root (W1)); Dialog 'Force push to origin/topic?' $null 'Force Push'; Check 'forced' { (G ls-remote origin refs/heads/topic) -match (G rev-parse HEAD) }
  Press 'Push'; Check 'nothing' { (In-Push) -contains 'There is nothing to push.' }; "push on: $(On 'Push')"; Press 'Cancel' (Get-Root (W1)); Check 'closed' { (W1) -eq $z }
  W 'b.txt' "new`n"; Send-Key $h 0x74; Check 'change' { Has 'b.txt' }; Type-Field 'Commit message' 'both'; Press 'Commit and Push'; Check 'window after commit' { (In-Push) -contains 'both' }; [T]::Key((W1), 0x0D); Check 'enter pushes' { (G ls-remote origin refs/heads/topic) -match (G rev-parse HEAD) }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
