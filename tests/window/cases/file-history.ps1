param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
$all = 'Rename to third|Change line five|Rename to second|Add the first file'
function Log-Rows { $r = Rows; $k = [array]::IndexOf($r, 'main'); if ($k -lt 0) { $k = 0 }; ($r | Select-Object -Skip ($k + 1) | ? { $_ -match ' ' -and $_ -notmatch '\.txt' }) -join '|' }
try {
  Start-Lite $R; Check 'log is there' { Has 'Fix login [web]' }; Type-Field 'Filter by author' 'ann'; Start-Sleep 1; $before = Log-Rows
  Click-On 'third.txt' -Right; Shot 'a-menu' (Get-Popup 'Menu'); Pick 'Show History'
  Check 'history of the changed file' { (Log-Rows) -eq $all }; "rows: $(Log-Rows)"; Shot 'b-history'
  $i = 0; foreach ($c in $all.Split('|')) { $i++; Click-On $c; Start-Sleep -Milliseconds 1200; Shot "c-$i" }
  Press 'Close History'; Check 'close restores the filter' { (Log-Rows) -eq $before }; "field: [$(Get-Value 'Filter by author')]"; Press 'Clear Filters'
  Check 'log' { Has 'Change line five' }; Click-On 'Change line five'; Check 'details' { Has 'second.txt' }; Click-On 'second.txt' -Right; Shot 'd-menu' (Get-Popup 'Menu'); Pick 'Show History'
  Check 'history from an old commit' { (Log-Rows) -eq 'Change line five|Rename to second|Add the first file' }; Shot 'e-old'
  Click-On 'feature'; Check 'a branch closes it' { (Has 'Work on the feature') -and -not (Find 'Close History') }; Press 'All'
  Press 'Files'; Check 'files' { Has 'other.txt' }; Click-On 'other.txt' -Right; Shot 'f-menu' (Get-Popup 'Menu'); Pick 'Show History'
  Check 'history of an unchanged file' { (Log-Rows) -eq 'Fix login [web]' }
  'y' | Out-File "$R\other.txt" -Encoding ascii; git -C $R commit -q -m 'Change other' other.txt; Send-Key $h 0x74
  Check 'F5 shows the new commit' { (Log-Rows) -eq 'Change other|Fix login [web]' }
  Click-On 'new.txt' -Right; Shot 'g-new' (Get-Popup 'Menu'); Send-Key (Get-Popup 'Menu') 0x1B
  Press 'Console'; Press 'Hide'; Click-On 'other.txt' -Right; Pick 'Show History'; Check 'opens the log' { (Find 'Close History') -and (Has 'Change other') }; Shot 'h-last'
  Press 'Repository'; Shot 'i-menu' (Get-Popup 'Menu')
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
