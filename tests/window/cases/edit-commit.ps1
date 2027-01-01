param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
function M($m, $x = 0, $l = 0, $pane = 1) { [S]::SendMessage($b[$pane], $m, [IntPtr]$x, [IntPtr]$l).ToInt64() }
function Subject { G log -1 --format=%s }
Put 'a.txt' "one`n"; Put 'b.txt' "one`n"; Put 'x.txt' "x`n"; G add -A; G commit -qm base
Put 'a.txt' "three`n"; Put 'b.txt' "two`n"
# An edit, a change by another program, and "Commit" before the automatic save. Invoke can take 2 s, so this is a mouse click.
function Commit-With($change) { [void](M 2024 0); Send-Text $b[1] 'k'; & $change; 0x200, 0x201, 0x202 | % { [void][S]::PostMessage($h, $_, [IntPtr][int]($_ -eq 0x201), $at) } }
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Check 'a is open' { Panes; (M 2006) -eq 6 }
  # Both files have the same committed text, and the edit gives them the same new text. Undo belongs to one file only.
  [void](M 2013); Send-Text $b[1] 'two'; [T]::Key($b[1], 0x0D); Start-Sleep -Milliseconds 300; Check 'a has the text of b' { [IO.File]::ReadAllText("$R\a.txt") -eq "two`n" }
  Check 'Undo of a' { (M 2174) -eq 1 }; Click-On 'b.txt'; Check 'no Undo in b' { (M 2174) -eq 0 }
  Set-Value 'Commit message' 'no'; $at = Point-Of (All (Is $A::NameProperty 'Commit') | ? { $_.Current.ControlType -eq $Types::Button } | Select-Object -Last 1) 20
  # A changed file that the list did not show
  Commit-With { Put 'x.txt' "new`n" }; Dialog 'The commit did not start' $null 'Close'; "said: $said"; if ((Subject) -ne 'base') { Fail 'a commit with a new file' }; Check 'the list has x' { Has 'x.txt' }
  # The user leaves the edit. The text on the disk is new to the user.
  Commit-With { Put 'b.txt' "other`n" }; Dialog 'Replace the file on disk?' $null 'Load from Disk'; Start-Sleep 2; if ((Subject) -ne 'base') { Fail 'a commit after Load from Disk' }; Check 'the text on the disk is open' { (M 2006) -eq 6 }
  Commit-With { [IO.File]::Delete("$R\b.txt") }; Dialog 'The edit was not saved' $null 'Discard My Edit'; Start-Sleep 2; if ((Subject) -ne 'base') { Fail 'a commit of the deletion' }
  # Without a surprise, the same click commits.
  Click-On 'a.txt'; Check 'a is open again' { Panes; (M 2006) -eq 4 }; Commit-With { }; Check 'committed' { (Subject) -eq 'no' }; Check 'with the edit' { (G show HEAD:a.txt) -eq 'ktwo' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
