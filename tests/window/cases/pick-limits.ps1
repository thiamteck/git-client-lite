param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; $B = "$Out\$(Get-Random)"
function New-Repo($name) { $script:R = "$B\$name"; git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; G config core.autocrlf false }
function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
function Esc { $m = Get-Popup 'Menu'; if ($m -ne $z) { Send-Key $m 0x1B } }
# Selects an entry that must be off. The menu then stays open.
function Off($row, $entry) { Start-Sleep -Milliseconds 300; Right-Ref $row; Pick $entry; Start-Sleep -Milliseconds 400; $o = (Get-Popup 'Menu') -ne $z; if (-not $o) { $script:bad++ }; "off: $entry $o"; Esc }
function Boxes { ([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ -and $_ -notlike '*Git Client Lite' }) -join ' / ' }
try { "width=1150`nheight=760`nlog_height=330`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  New-Repo 'one'; W a.txt "1`n"; G add .; G commit -qm base; W a.txt "s`n"; G stash push -q -m put; G switch -qc side; W a.txt "side`n"; G commit -qam 'side a'; G switch -q main; W a.txt "main`n"; G commit -qam 'main a'; $one = $R
  G cherry-pick side; $head = G rev-parse HEAD; Start-Lite $R; Check 'operation after a restart' { (Has 'Conflicts') -and (Has 'main a') }
  Click-On 'All'; Off 'side a' 'Cherry-Pick'; Off 'side a' 'Revert Commit'; Off 'main a' 'Undo Commit'; Off 'a.txt' 'Stash Changes...'; Click-On 'Stash'; Check 'stash' { Has 'put' }; Off 'put' 'Apply'; Off 'put' 'Drop...'; Check 'same HEAD' { (G rev-parse HEAD) -eq $head }
  G cherry-pick --abort; New-Repo 'two'; W a.txt "2`n"; G add .; G commit -qm two; $two = $R
  Stop-Lite; Start-Lite $two; Close-Window; [void]$p.WaitForExit(4000)
  Start-Lite $one; Check 'one again' { Has 'main a' }; Click-On 'main a'; Right-Ref 'side'; Pick 'Rename...'; Check 'rename dialog' { (Get-Popup 'Rename Branch') -ne $z }
  Check 'the dialog blocks the main window' { -not [U]::IsWindowEnabled($h) }
  # UI Automation can still open another repository. The rename then belongs to no open repository.
  $before = (git -C $two for-each-ref) -join '|'; Press 'Repository'; Press 'two' (Get-Root (Wait-Popup 'Menu')); Check 'second repository' { Has 'two' }
  Dialog 'Rename Branch' 'other' 'Rename'; Start-Sleep 1; Check 'no branch has a new name' { ((git -C $two for-each-ref) -join '|') -eq $before -and ((git -C $one branch '--format=%(refname:short)') -join ',') -eq 'main,side' }; Check 'no dialog' { -not (Boxes) }
  Stop-Lite; Set-Size 1150 580; New-Repo 'empty'; W a.txt "e`n"; Start-Lite $R; Start-Sleep 1; "empty rows: $((Rows) -join '|')"
  Click-On 'Stash'; Check 'button off without a commit' { -not (Find 'Stash Changes...').Current.IsEnabled }; Right-Ref 'All'; Check 'All has no menu' { (Get-Popup 'Menu') -eq $z }; Esc
  Stop-Lite; Set-Size 1150 580; $R = $one; G stash drop -q; G switch -q --detach main; Start-Lite $R; Check 'detached' { Has 'main a' }; Click-On 'All'
  Right-Ref 'main'; Pick 'Delete...'; Start-Sleep 1; Check 'main is gone' { -not (G branch --list main) -and -not (Boxes) }; Right-Ref 'side'; Pick 'Delete...'; Dialog 'Delete side?' '' 'Cancel'; Check 'side is still there' { G branch --list side }
  Right-Ref 'main a'; Pick 'Undo Commit'; Check 'undo while detached' { (G log -1 --format=%s) -eq 'base' }; Check 'the change is staged, without a branch or a dialog' { (G status --porcelain) -eq 'M  a.txt' -and -not (G branch --show-current) -and -not (Boxes) }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
