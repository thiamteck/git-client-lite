param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; $ErrorActionPreference = 'Continue'
git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; [IO.File]::WriteAllText("$R\a.txt", "1`n"); G add .; G commit -qm base; G switch -q --orphan fresh
try { Start-Lite $R; Check 'log' { Has 'base' }
  foreach ($entry in 'Cherry-Pick', 'Revert Commit', 'Undo Commit') { Right-Ref 'base'; Pick $entry; Start-Sleep -Milliseconds 500; $m = Get-Popup 'Menu'; Check "$entry is off" { $m -ne $z } 300; if ($m -ne $z) { Send-Key $m 0x1B } }
  Right-Ref 'base'; Pick 'New Branch...'; Dialog 'New Branch' 'x' 'Create'; Check 'new branch works' { (G branch --show-current) -eq 'x' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
