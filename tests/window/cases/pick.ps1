param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; $ErrorActionPreference = 'Continue'
function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
function D($f) { if (Test-Path "$R\$f") { [IO.File]::ReadAllText("$R\$f") -replace "`n", '|' } else { '(none)' } }
function Top { G log -1 --format=%s }
function Do-It($row, $entry) { Start-Sleep -Milliseconds 500; Right-Ref $row; Pick $entry }
git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; G config core.autocrlf false
W a.txt "1`n2`n3`n"; W b.txt "b`n"; G add .; G commit -qm base; G switch -qc side; W c.txt "c`n"; G add .; G commit -qm 'add c'; W a.txt "1`nside`n3`n"; G commit -qam 'side a'; G switch -q main; W a.txt "1`nmain`n3`n"; G commit -qam 'main a'
try { "width=1150`nheight=760`nlog_height=330`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  W b.txt "open work`n"; Start-Lite $R; Check 'log' { Has 'side a' }
  Right-Ref 'add c'; "menu: $(Items)"; Shot 'menu' (Get-Popup 'Menu'); Pick 'Cherry-Pick'; Check 'picked' { (Top) -eq 'add c' -and (D c.txt) -eq 'c|' }; "status: $(G status --porcelain)"
  Do-It 'side a' 'Undo Commit'; Start-Sleep -Milliseconds 700; Check 'undo is off for another commit' { (Get-Popup 'Menu') -ne $z -and (Top) -eq 'add c' }; Send-Key (Get-Popup 'Menu') 0x1B
  $script:c = G rev-parse side~1; Click-On 'All'; $n = G rev-list --count HEAD; Do-It 'add c' 'Cherry-Pick'; Dialog 'Nothing to cherry-pick' '' 'Close'; Check 'no new commit' { (G rev-list --count HEAD) -eq $n }
  Do-It 'add c' 'Revert Commit'; Check 'reverted' { (Top) -eq 'Revert "add c"' -and (D c.txt) -eq '(none)' }; Check 'row' { Has 'Revert "add c"' }
  Set-Value 'Commit message' 'typed'; Do-It 'Revert "add c"' 'Undo Commit'; Check 'undone' { (Top) -eq 'add c' }; Start-Sleep 1; "message: $((Get-Value 'Commit message') -replace "`n", '|')"; "status: $(G status --porcelain)"; Shot 'undone'
  G reset -q -- c.txt; G checkout -q -- c.txt; Send-Key $h 0x74; Start-Sleep 1
  W a.txt "1`nopen`n3`n"; Do-It 'side a' 'Cherry-Pick'; Dialog 'Cherry-Pick failed' '' 'Close'; "said: $($said.Substring(0, [Math]::Min(190, $said.Length)))"; "a: $(D a.txt)"
  Do-It 'main a' 'Revert Commit'; Dialog 'Revert Commit failed' '' 'Close'; "a: $(D a.txt)"
  G checkout -q -- a.txt; Send-Key $h 0x74; Set-Value 'Commit message' ''; Click-On 'Files'; Do-It 'side a' 'Cherry-Pick'; Check 'conflict in the Commit tab' { Has 'Conflicts' }; "message: $(Get-Value 'Commit message')"
  Do-It 'main a' 'Cherry-Pick'; Start-Sleep -Milliseconds 500; Check 'off during an operation' { (Get-Popup 'Menu') -ne $z }; Shot 'open' (Get-Popup 'Menu'); Send-Key (Get-Popup 'Menu') 0x1B
  Click-On 'a.txt'; Check 'panes' { Find 'Accept Theirs' }; Press 'Accept Theirs'; Check 'solved' { -not (Has 'Conflicts') }; Press-Last 'Commit'; Check 'committed' { (Top) -eq 'side a' -and (G show HEAD:a.txt) -eq '1|side|3' }; "status: $(G status --porcelain), b: $(D b.txt)"
  G update-ref refs/remotes/origin/main HEAD; Send-Key $h 0x74; Start-Sleep 1; $t = G rev-parse HEAD; Do-It 'side a' 'Undo Commit'; Dialog 'Undo Commit failed' '' 'Close'; Check 'the commit on the remote stays' { (G rev-parse HEAD) -eq $t }
  "dialogs left: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
