param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false; G config commit.gpgsign false
function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
function C($f, $t, $m) { W $f $t; G add -A; G commit -qm $m }
C 'a.txt' "1`n2`n3`n" 'base'; W 'k.txt' "k`n"; G add -A; G commit -qm 'Add k'; G switch -qc topic
C 'a.txt' "1`ntopic one`n3`n" 'Topic one'; C 'b.txt' "b`n" 'Topic two'; C 'a.txt' "1`ntopic three`n3`n" 'Topic three'; $old = G rev-parse HEAD
G switch -q main; C 'a.txt' "1`nmain`n3`n" 'Main change'; G switch -q topic; W 'k.txt' "open work`n"
function Banner { ((Texts2) | ? { $_ -match '^Rebase: ' }) -join ' ' }
function On($name) { $e = Find $name; if ($e) { $e.Current.IsEnabled } }
function K { [IO.File]::ReadAllText("$R\k.txt").Trim() }
function Start-Rebase { Press 'Branch'; Pick 'Rebase Current onto...'; Start-Sleep -Milliseconds 400; "items: $(Items)"; Pick 'main' }
try {
  Start-Lite $R; Check 'log' { Has 'Topic three' }
  Start-Rebase; Check 'stops at the first commit' { (Banner) -match 'commit 1 of 3, Topic one' }; "banner: $((Banner) -replace '\s+', ' ')"
  "continue: $(On 'Continue'), skip: $(On 'Skip Commit...'), abort: $(On 'Abort Rebase...'), commit: $(On 'Commit and Push'), message: [$(Get-Value 'Commit message')]"; Check 'branch name stays' { Find 'topic' }
  Click-On 'a.txt'; Check 'panes' { Find 'Apply' }; Panes; Shot 'r-stop'
  Press 'Accept Yours'; Check 'solved' { (Banner) -match 'Select Continue' }; "a: $([IO.File]::ReadAllText("$R\a.txt") -replace "`n", '|')"; Shot 'r-solved'
  Press 'Continue'; Check 'conflicts are over' { (G status) -notmatch 'rebase in progress' }; "log: $(G log --format=%s)"; Check 'banner is gone' { -not (Banner) }; "k: $(K)"; "head: $(G branch --show-current)"
  # Again, with skip and abort.
  G checkout -q -- k.txt; G reset -q --hard $old; W 'k.txt' "open work`n"; Send-Key $h 0x74; Start-Sleep 1
  Right-Ref 'main'; "ref items: $(Items)"; Pick 'Rebase Current onto This Branch'; Check 'stops again' { (Banner) -match 'commit 1 of 3' }
  Press 'Skip Commit...'; Dialog 'Skip this commit?' $null 'Skip Commit'; "said: $said"; Check 'next conflict' { (Banner) -match 'commit 3 of 3, Topic three' }; "log: $(G log --format=%s)"
  Press 'Abort Rebase...'; Dialog 'Abort the rebase?' $null 'Abort Rebase'; Check 'aborted' { -not (Banner) }; Check 'the branch and the open work are as before' { (G rev-parse HEAD) -eq $old -and (K) -eq 'open work' -and (G branch --show-current) -eq 'topic' }
  # Open changes that do not fit.
  G checkout -q -- k.txt; G switch -q main; C 'k.txt' "main k`n" 'Main k'; G switch -q -c other main~1; C 'z.txt' "z`n" 'Other'; W 'k.txt' "open work`n"; Send-Key $h 0x74; Start-Sleep 1
  Right-Ref 'main'; Pick 'Rebase Current onto This Branch'; Dialog 'Some open changes do not fit' $null 'Close'; "said: $said"; Check 'conflict' { Has 'Conflicts' }; "stash: $(G stash list)"
  G checkout -q -f; G reset -q --hard; Send-Key $h 0x74; Start-Sleep 1; Right-Ref 'main'; Pick 'Rebase Current onto This Branch'; Dialog 'Nothing to rebase' $null 'Close'; "said: $said"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
