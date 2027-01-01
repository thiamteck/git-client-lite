param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
function M($m, $a = 0, $l = 0) { [S]::SendMessage($b[0], $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Width { M 2243 1 }
function Margin-Click($line) { $x = (M 2243 0) + 20; $y = (M 2279 0) * ((M 2220 $line) - (M 2152)) + 5; [S]::Click($b[0], $x, $y); Start-Sleep -Milliseconds 300 }
function Message { (Texts2) -join ' ' }
try {
  Start-Lite $R; Check 'log is there' { Has 'Fix login [web]' }
  Click-On 'third.txt'; Start-Sleep 1; "button in the diff: $([bool](Find 'Annotate'))"; Press 'File'; Check 'button in the file' { Find 'Annotate' }
  Panes; "width before: $(Width)"; Press 'Annotate'; Check 'annotations' { (Width) -gt 50 }; Shot 'a-on'
  Margin-Click 4; Check 'click shows the commit' { (Texts2) -match 'Bob Ray <' -or (Has 'second.txt') }; Shot 'b-click'
  Margin-Click 8; Start-Sleep 1; Check 'a line that is not committed keeps the details' { Has 'second.txt' }
  Press 'Hide Log'; Type-Field 'Commit message' 'x'; Margin-Click 0; Check 'opens the log at the first commit' { Has 'first [x].txt' }; Shot 'c-opened'
  Type-Field 'Filter by author' 'bob'; Check 'filter' { -not (Has 'Rename to third') }; Margin-Click 0; Check 'commit that is not in the list' { Has 'first [x].txt' }; Shot 'd-filtered'
  Press 'Clear Filters'
  Press 'Files'; Check 'files' { Has 'other.txt' }; Click-On 'other.txt'; Check 'stays on in the next file' { (Width) -gt 50 -and (M 2154) -eq 2 }; Shot 'e-other'
  Click-On 'new.txt'; Start-Sleep 1; "unversioned: button $([bool](Find 'Annotate')), width $(Width)"
  Click-On 'other.txt'; Check 'on again' { (Width) -gt 50 }; $wide = Width; git -C $R -c user.name='A much longer name of somebody' commit -q --author 'A much longer name of somebody <l@example.invalid>' --allow-empty -m e
  'x','added' | Out-File "$R\other.txt" -Encoding ascii; Send-Key $h 0x74; Start-Sleep 1; Press 'File'; Check 'reload with a new line' { (M 2154) -eq 3 -and (Width) -gt 50 }; Shot 'f-changed'
  git -C $R commit -q --author 'A much longer name of somebody <l@example.invalid>' -m 'second line' other.txt; Send-Key $h 0x74; Start-Sleep 1; Check 'F5 after a commit' { (Width) -gt ($wide + 40) }; Shot 'g-committed'
  Click-On 'Change line five'; Check 'details' { Has 'second.txt' }; Click-On 'second.txt' -Right; Pick 'Annotate'; Check 'file in a commit' { (Width) -gt 50 -and (M 2154) -gt 50 }; Shot 'h-commit'
  Press 'Diff'; Start-Sleep 1; "diff: width $(Width), button $([bool](Find 'Annotate')), lines $(M 2154)"; Shot 'i-diff'
  Press 'File'; Check 'back' { (Width) -gt 50 }; Press 'Annotate'; Check 'off' { (Width) -eq 0 }; Shot 'j-off'; "dialogs: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
