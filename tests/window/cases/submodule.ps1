param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 640 60
$R = "$Out\lib$(Get-Random)"; $lib = $R; git init -q -b main $R
function Put($text) { [IO.File]::WriteAllText("$lib\a.txt", $text) }
Put "base`n"; G add -A; G commit -qm base
foreach ($name in 'yours', 'theirs') { G switch -q -c $name main; Put "$name`n"; G commit -qam "lib $name" }
$yours = G rev-parse yours; $theirs = G rev-parse theirs; G switch -q main
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; G -c protocol.file.allow=always submodule --quiet add $lib.Replace('\', '/') sub; G commit -qm base
G switch -q -c side; G -C sub checkout -q --detach $theirs; G commit -qam side
G switch -q main; G -C sub checkout -q --detach $yours; G commit -qam main; G merge side | Out-Null
try {
  Start-Lite $R; Check 'a conflict' { Has 'sub' }; Click-On 'sub'
  Check 'both commits' { $t = (Texts2) -join ' '; $t -like "*Yours: $($yours.Substring(0, 7)) lib yours*Theirs: $($theirs.Substring(0, 7)) lib theirs*" }; Shot 'a-sides'
  # A change in the submodule stops the app.
  [IO.File]::WriteAllText("$R\sub\a.txt", "my work`n"); Press 'Accept Theirs'; Dialog 'Accept Theirs failed' $null 'Close'; Check 'the reason' { $said -like '*has changes that are not in a commit*' }; "said: $said"
  Check 'nothing moved' { (G -C sub rev-parse HEAD) -eq $yours -and (G ls-files -u).Split('|').Count -eq 3 }
  G -C sub checkout -q -- a.txt; Press 'Accept Theirs'; Check 'solved' { -not (G ls-files -u) -and (G -C sub rev-parse HEAD) -eq $theirs }
  Check 'no conflict in the tab' { -not (Has 'Conflicts') }; Set-Value 'Commit message' 'merged'; Press-Last 'Commit' 0
  Check 'the merge is complete' { (G log -1 --format=%s) -eq 'merged' -and (G rev-parse HEAD:sub) -eq $theirs -and -not (G status --porcelain) }
} catch { $script:bad++; "note: $_ $($_.ScriptStackTrace)" } finally { Finish }
