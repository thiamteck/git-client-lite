param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; $ErrorActionPreference = 'Continue'
function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; G config core.autocrlf false
W a.txt "1`n"; W b.txt "b`n"; G add .; G commit -qm base; W a.txt "2`n"; W n.txt "new`n"; G add .; G commit -qm second; W a.txt "3`n"; G commit -qam third; G branch feature/z; W b.txt "open work`n"; W other.txt "other`n"
try { "width=1150`nheight=760`nlog_height=330`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  Start-Lite $R; Check 'log' { Has 'second' }; Right-Ref 'second'; Pick 'Revert Commit'; Check 'conflict' { Has 'Conflicts' }; Click-On 'a.txt'; Check 'panes' { Find 'Accept Theirs' }; Press 'Accept Theirs'; Check 'solved' { -not (Has 'Conflicts') }
  Press-Last 'Commit'; Check 'committed' { (G log -1 --format=%s) -eq 'Revert "second"' }; "files: $(G show --format= --name-status HEAD); left: $(G status --porcelain)"
  Start-Sleep 1; Right-Ref 'main'; Pick 'New Branch...'; Dialog 'New Branch' 'x' 'Create'; Check 'branch x' { (G branch --show-current) -eq 'x' }
  "dialogs left: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
