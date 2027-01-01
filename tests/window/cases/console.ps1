param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\first"; $R2 = "$Out\second"
foreach ($folder in $R, $R2) { git init -q -b main $folder; [IO.File]::WriteAllText("$folder\a.txt", "one`n"); git -C $folder add -A; git -C $folder commit -qm 'First commit' }
function Hook($text) { [IO.File]::WriteAllText("$R\.git\hooks\pre-commit", "#!/bin/sh`n$text`n") }
function Shown { ((Texts2) + (Texts $h)) -join "`n" }
function Commit-It($message) { $c = New-Object Windows.Automation.AndCondition((Is $A::NameProperty 'Commit message'), (Is $A::ControlTypeProperty $Types::Edit)); (Get-Root).FindFirst($Scope::Descendants, $c).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($message); Start-Sleep -Milliseconds 300; Press-Last 'Commit' 300 }
function Idle { (Find 'Pull').Current.IsEnabled }
try {
  Add-Content "$env:APPDATA\git-client-lite\state.txt" "recent=$R2" -Encoding ascii
  [IO.File]::WriteAllText("$R\a.txt", "two`n"); Start-Lite $R; Check 'log' { Has 'First commit' }; Check 'filters' { Find 'Filter by author' }
  Press 'Console'; Check 'no filters beside the console' { -not (Find 'Filter by author') }
  Commit-It 'Second commit'; Check 'the action and its command' { (Shown) -match '\d\d:\d\d:\d\d  Commit\n' -and (Shown) -match 'git commit --quiet --only -m "Second commit"' -and (Shown) -match '  a\.txt' }; Check 'idle' { Idle }; Shot 'a-commit'
  Hook 'echo the hook says no; exit 1'; [IO.File]::WriteAllText("$R\a.txt", "three`n"); Send-Key $h 0x74; Check 'file' { Has 'a.txt' }
  Commit-It 'Third commit'; Dialog 'Commit failed' $null 'Close'; Check 'a failed action' { (Shown) -match '  Commit failed' -and (Shown) -match 'the hook says no' }; Shot 'b-failed'
  # This commit uses a copy of the index, so other commands run before the hook.
  Hook 'sleep 6'; [void](G rm -q --cached a.txt); [IO.File]::WriteAllText("$R\.git\info\exclude", "a.txt`n"); Send-Key $h 0x74; Start-Sleep 2
  Commit-It 'Slow commit'; Check 'commands show during the action' { (Shown) -match 'git rm --quiet --cached' -and -not (Idle) } 5000; Shot 'c-running'; Check 'idle' { Idle } 15000; Check 'the last command' { (Shown) -match 'Slow commit' }
  Press 'Log'; Check 'the log is back' { (Has 'Slow commit') -and (Find 'Filter by author') }; Press 'Console'
  Press 'Repository'; Pick 'second'; Check 'an old action names its repository' { (Shown) -match '  Commit in first' -and (Shown) -match '  Commit in first failed' }; Shot 'd-other'
  Press 'Hide'; Check 'hidden' { -not (Find 'Clear') -and -not (Find 'Filter by author') }; Press 'Show'; Check 'the console is back' { Find 'Clear' }
  Press 'Clear'; Check 'empty' { (Shown) -notmatch 'git commit' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
