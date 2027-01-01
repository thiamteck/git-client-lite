param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\bookshop"; New-Sample merge-repo.sh $R; Set-Size 1280 860 130
function M($m, $a = 0, $l = 0, $w = $b[1]) { [S]::SendMessage($w, $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Lines { ($b | % { M 2154 0 0 $_ }) -join ' ' }
# Equal lines of the three panes are at the same height, so the last lines are too.
function Aligned { @($b | % { M 2220 ((M 2154 0 0 $_) - 1) 0 $_ } | Select-Object -Unique).Count -eq 1 }
function Press-Block($line) { [S]::Click($b[1], (M 2243 0) + 20, ((M 2220 $line) - (M 2152)) * (M 2279 0) + 5); Start-Sleep -Milliseconds 1200 }
function Can-Commit { (All (Is $A::NameProperty 'Commit and Push') | ? { $_.Current.ControlType -eq $Types::Button } | Select-Object -Last 1).Current.IsEnabled }
function Status { G status -s }
function Start-Merge { Press 'Branch'; Pick 'Merge into Current...'; Pick 'feature/discount'; Check 'conflicts' { Has 'Conflicts' } }
$order = "$R\src\shop\Order.java"; $message = "Merge branch 'feature/discount'"
try {
  Start-Lite $R; Start-Merge; Check 'message of the merge' { (Get-Value 'Commit message') -eq $message }; Check 'commit is off' { -not (Can-Commit) }
  Press 'Order.java'; Start-Sleep 1; Panes; Check 'three panes' { (Lines) -eq '29 39 32' -and (Aligned) }; Check 'cursor is in the first conflict' { (M 2166 (M 2008)) -eq 14 }; Shot 'order'
  Press-Block 14; Check 'take yours' { (Lines) -eq '29 32 32' -and (Aligned) }
  $size = M 2006; $at = M 2008; Send-Key $h 0x74; Start-Sleep 1; Check 'a refresh keeps text, cursor and undo' { (M 2006) -eq $size -and (M 2008) -eq $at -and (M 2174) -eq 1 }
  Send-Text $b[1] 'abc'; $size = M 2006; Press 'messages.properties'; Check 'other file' { (Lines) -eq '4 10 4' -and (Aligned) }
  Press 'Order.java'; Check 'the result is still there' { (M 2006) -eq $size }
  Close-Window; Dialog 'Close without Apply?' $null 'Cancel'; Start-Sleep 1; Check 'the window is open' { -not $p.HasExited }
  Press 'Accept Theirs'; Dialog 'Discard your result?' $null 'Cancel'; Start-Sleep 1; Check 'the result stays' { (M 2006) -eq $size }
  Press 'Apply'; Check 'Order.java is solved' { (Status) -match 'M  src/shop/Order.java' }; Check 'with the typed text' { [IO.File]::ReadAllText($order).Contains('abc') }
  Check 'a diff without the merge steps' { -not [U]::IsWindowVisible($b[2]) -and (M 2174) -eq 0 }
  Press 'messages.properties'; Check 'the file again' { (Lines) -eq '4 10 4' -and (Aligned) }; Press-Block 1; Press 'Apply'; Check 'CRLF and Chinese text do not change' { (Status) -notmatch 'messages' -and -not (G diff HEAD -- src/shop/messages.properties) }
  # A solved file leaves the list, and the rows below it move.
  Check 'messages left the list' { -not (Has 'messages.properties') }; Press 'notes.txt'; Start-Sleep 1; Press 'Accept Yours'; Check 'the deleted file stays deleted' { -not (Test-Path "$R\docs\notes.txt") -and (Status) -notmatch 'notes' }; Check 'idle' { (Find 'Pull').Current.IsEnabled }; Check 'notes left the list' { -not (Has 'notes.txt') }
  Press 'logo.png'; Check 'buttons of the picture' { Find 'Accept Theirs' }; 'edited' | Out-File "$R\docs\logo.png" -Encoding ascii; Press 'Accept Theirs'; Dialog 'Replace the file on disk?' $null 'Replace'
  Check 'all is solved' { (Status) -eq 'A  docs/discounts.md|M  docs/logo.png|M  src/shop/Order.java' }; Check 'commit is on' { Can-Commit }
  Press-Last 'Commit'; Check 'the commit has two parents' { (G log -1 '--format=%s') -eq $message -and ((G log -1 '--format=%p') -split ' ').Count -eq 2 }; Check 'the message is empty' { -not (Get-Value 'Commit message') }
  G reset -q --hard HEAD~1; Send-Key $h 0x74; Start-Sleep 1; Start-Merge
  Press 'Abort Merge...'; Dialog 'Abort the merge?' $null 'Abort Merge'; Check 'the merge is gone' { -not (Status) -and -not (Has 'Conflicts') -and -not (Get-Value 'Commit message') }
  Check 'no dialog is open' { (Titles) -eq 'bookshop - Git Client Lite' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
