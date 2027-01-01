param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; $name = 'History for Selection'
$lines = 1..300 | % { "line $_" }
function Save($file, $message) { [IO.File]::WriteAllText("$R\$file", ($lines -join "`n") + "`n"); if ($message) { G add -A; G commit -qm $message } }
function Title { (Texts2) -match '^History of ' -join '' }
function Commits { ((Rows) -match ' ' -notmatch '\.txt|blocks') -join '|' }
# Selects lines in a pane, and opens the menu there. The numbers start at 1.
function Select-Lines($pane, $first, $last) { [void][S]::SendMessage($b[$pane], 2024, [IntPtr]($first - 1), $z); $s = [S]::SendMessage($b[$pane], 2167, [IntPtr]($first - 1), $z); $e = [S]::SendMessage($b[$pane], 2136, [IntPtr]($last - 1), $z); [void][S]::SendMessage($b[$pane], 2160, $s, $e); Start-Sleep -Milliseconds 200; [void][S]::PostMessage($b[$pane], 0x7B, $b[$pane], [IntPtr]-1); Start-Sleep -Milliseconds 300 }
function Shown { Panes; $top = [S]::SendMessage($b[1], 2152, $z, $z).ToInt32(); $top + 1; $top + [S]::SendMessage($b[1], 2370, $z, $z).ToInt32() }
Save 'old.txt' 'Add lines'; $lines[250] = 'better 251'; Save 'old.txt' 'Change line 251'; $lines = @('top') + $lines; Save 'old.txt' 'Add a top line'
G mv old.txt new.txt; $lines[251] = 'best 251'; $lines[5] = 'six'; Save 'new.txt' 'Rename and change'; $lines[99] = 'hundred'; Save 'new.txt' 'Change line 100'
$all = 'Rename and change|Change line 251|Add lines'
try {
  Start-Lite $R; Check 'log' { Has 'Change line 100' }; Press 'Files'; Click-On 'new.txt' -Dx 60; Check 'file' { Panes; [S]::SendMessage($b[0], 2154, $z, $z).ToInt32() -gt 300 }
  Select-Lines 0 252 253; "menu: $(Items)"; Shot 'a-menu' (Get-Popup 'Menu'); Pick "Show $name"; Check 'two lines' { (Commits) -eq $all }; "$(Title): $(Commits)"; Check 'title' { (Title) -like 'History of new.txt:252-253*' } 300; Shot 'b-history'
  Click-On 'Change line 251' -Dx 200; Check 'the diff shows the line' { $s = Shown; $s[0] -le 251 -and $s[1] -ge 251 -and [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 301 }; "lines: $(Shown)"; Shot 'c-diff'
  # From an old commit. The left side belongs to its parent, where the file has another name.
  Click-On 'Rename and change' -Dx 200; Check 'rename' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 302 }; Start-Sleep 1; Select-Lines 0 252 252; Pick "Show $name"; Check 'left side' { (Title) -match '^History of old.txt:252 at [0-9a-f]{8}$' }; Check 'older commits' { (Commits) -eq 'Change line 251|Add lines' }
  Press 'Close History'; Check 'closed' { -not (Title) -and (Has 'Change line 100') }
  # With changes that are not committed, and not saved
  $lines = @('zero', 'zero') + $lines; $lines[101] = 'new hundred'; Save 'new.txt'; Press 'Commit'; Send-Key $h 0x74; Check 'change' { Has 'new.txt' }; Click-On 'new.txt' -Dx 200; Check 'diff' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 304 }
  Start-Sleep 1; [void][S]::SendMessage($b[1], 2024, $z, $z); Send-Text $b[1] 'Q'
  Select-Lines 1 254 254; Pick "Show $name"; Check 'the committed line' { (Title) -like 'History of new.txt:252*' -and (Commits) -eq $all }; "$(Title)"; Check 'the edit is saved' { (Get-Content "$R\new.txt" -TotalCount 1) -eq 'Qzero' }
  Panes; Select-Lines 1 1 2; Pick "Show $name"; Dialog 'No history' $null 'Close'; "said: $said"; Check 'the log stays' { (Title) -like '*:252*' } 300
  Panes; Select-Lines 0 100 100; Pick "Show $name"; Check 'left side of a change' { (Title) -like 'History of new.txt:100*' -and (Commits) -eq 'Change line 100|Add lines' }
  # New commits do not move the lines.
  G commit -qam 'Save all'; Send-Key $h 0x74; Start-Sleep 2; Check 'still the same' { (Commits) -eq 'Change line 100|Add lines' }
  [IO.File]::WriteAllText("$R\fresh.txt", "one`n"); Send-Key $h 0x74; Check 'new file' { Has 'fresh.txt' }; Click-On 'fresh.txt' -Dx 200; Check 'fresh' { Panes; [S]::SendMessage($b[0], 2154, $z, $z).ToInt32() -eq 2 }; Select-Lines 0 1 1; $m = Wait-Popup 'Menu'; Check 'off for a new file' { -not (Find "Show $name" (Get-Root $m)).Current.IsEnabled } 300; Send-Key $m 0x1B
  # Line ends that Git does not count
  [IO.File]::WriteAllText("$R\mac.txt", "one`rtwo`rthree`n"); G add -A; G commit -qm mac; Press 'Files'; Send-Key $h 0x74; Check 'mac' { Has 'mac.txt' }; Click-On 'mac.txt' -Dx 60; Check 'mac file' { Panes; [S]::SendMessage($b[0], 2154, $z, $z).ToInt32() -eq 4 }; Select-Lines 0 2 2; Pick "Show $name"; Dialog 'No history' $null 'Close'; "said: $said"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
