param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
try {
  Start-Lite $R; $head = git -C $R rev-parse HEAD; Press 'Branch'; Pick 'Merge into Current...'; Pick 'feature'; Check 'message' { (Get-Popup 'Nothing to merge') -ne $z }; Shot 'a' (Get-Popup 'Nothing to merge'); Press 'Close' (Get-Root (Get-Popup 'Nothing to merge'))
  Check 'same HEAD' { (G rev-parse HEAD) -eq $head }
  git -C $R stash -q; git -C $R switch -q feature; 'z' | Out-File "$R\z.txt" -Encoding ascii; git -C $R add z.txt; git -C $R commit -q -m 'More work'; git -C $R switch -q main; Send-Key $h 0x74; Start-Sleep 1
  Press 'Branch'; Pick 'Merge into Current...'; Pick 'feature'; Check 'a real merge still works' { (git -C $R log -1 --format=%s) -eq "Merge branch 'feature'" }; "dialogs: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
