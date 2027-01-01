param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; $Bare = "$R.git"; $O = "$R-other"
git init -q --bare -b main $Bare; git init -q -b main $R
function Setup($dir) { git -C $dir config user.name T; git -C $dir config user.email t@example.invalid; git -C $dir config core.autocrlf false; git -C $dir config commit.gpgsign false }
Setup $R; function C($dir, $f, $t, $m) { [IO.File]::WriteAllText("$dir\$f", $t); git -C $dir add -A 2>$null; git -C $dir commit -qm $m }
C $R 'a.txt' "1`n" 'base'; G remote add origin $Bare; G push -q -u origin main; git clone -q $Bare $O 2>$null; Setup $O
function Other($f, $t, $m) { C $O $f $t $m; git -C $O pull -q --no-rebase --no-edit 2>$null; git -C $O push -q 2>$null }
function Top { Get-Popup 'Push Commits' }
function Same { (G ls-remote origin refs/heads/main).Substring(0, 40) -eq (G rev-parse HEAD) }
$ask = 'Merge or rebase, and push again?'
try {
  C $R 'mine.txt' "1`n" 'Mine 1'; Other 'o1.txt' '1' 'Other 1'; Start-Lite $R; Check 'log' { Has 'Mine 1' }
  Press 'Pull'; Check 'question' { (Get-Popup 'Merge or rebase?') -ne $z }; Shot 'd-pull' (Get-Popup 'Merge or rebase?'); Dialog 'Merge or rebase?' $null 'Cancel'; Start-Sleep 1; "still: $(G log -1 --format=%s)"
  Press 'Pull'; Dialog 'Merge or rebase?' $null 'Rebase'; "said: $said"; Check 'rebased' { (G log --format=%s) -eq 'Mine 1|Other 1|base' }; Check 'idle' { (Find 'Push').Current.IsEnabled }
  # The remote gets a commit that this repository does not know.
  Other 'o2.txt' '2' 'Other 2'; Press 'Push'; Check 'window' { (Top) -ne $z }; Press 'Push' (Get-Root (Top)); Check 'push again?' { (Get-Popup $ask) -ne $z }; Dialog $ask $null 'Rebase'; "said: $said"
  Check 'pushed after a rebase' { (Same) -and (G log --format=%s) -eq 'Mine 1|Other 2|Other 1|base' }; Check 'idle' { (Find 'Push').Current.IsEnabled }
  C $R 'mine.txt' "2`n" 'Mine 2'; git -C $O pull -q 2>$null; Other 'o3.txt' '3' 'Other 3'; Send-Key $h 0x74; Start-Sleep 1; Press 'Push'; Check 'window' { (Top) -ne $z }; Press 'Push' (Get-Root (Top)); Dialog $ask $null 'Merge'; Check 'pushed after a merge' { (Same) -and (G log -1 --format=%s) -like 'Merge remote*' }; Check 'idle' { (Find 'Push').Current.IsEnabled }
  # A conflict stops before the second push.
  C $R 'a.txt' "mine`n" 'Mine 3'; git -C $O pull -q 2>$null; Other 'a.txt' "other`n" 'Other 4'; Send-Key $h 0x74; Start-Sleep 1; Press 'Push'; Check 'window' { (Top) -ne $z }; Press 'Push' (Get-Root (Top)); Dialog $ask $null 'Rebase'; Check 'conflict' { Has 'Conflicts' }; Start-Sleep 1; "windows: $(([U]::Windows($p.Id)) -join " ; "), remote: $(git -C $Bare log -1 --format=%s main)"
  Click-On 'a.txt'; Check 'panes' { Find 'Accept Yours' }; Press 'Accept Yours'; Check 'solved' { (Find 'Continue').Current.IsEnabled }; Press 'Continue'; Check 'done' { (G log -1 --format=%s) -eq 'Mine 3' }; "a: $(G show HEAD:a.txt)"
  # Commits that are on another remote branch, and a merge.
  G push -q origin HEAD:refs/heads/copy; G branch -q old HEAD~3; G switch -q -c side old; C $R 's.txt' 's' 'Side'; G switch -q main; Send-Key $h 0x74; Start-Sleep 1; Right-Ref 'side'; Pick 'Rebase Current onto This Branch'; Check 'warning' { (Get-Popup 'Rebase these commits?') -ne $z }; Dialog 'Rebase these commits?' $null 'Cancel'; "said: $said"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
