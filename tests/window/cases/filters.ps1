param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
try {
  Start-Lite $R; Check 'log is there' { Has 'Fix login [web]' }; Shot 'a-start'
  Type-Field 'Search text or hash' '[WEB]'
  Check 'text filter' { (Has 'Fix login [web]') -and -not (Has 'Change line five') }; Shot 'b-text'
  Click-On 'Search text or hash'; Send-Key $h 0x1B; Check 'escape restores' { Has 'Change line five' }; "field: [$(Get-Value 'Search text or hash')]"
  Type-Field 'Filter by author' 'ann'; Type-Field 'Filter by path' 'THIRD'
  Check 'author and path' { (Has 'Rename to third') -and -not (Has 'Rename to second') -and -not (Has 'Fix login [web]') }; Shot 'c-two'
  Press 'Filter by date'; Shot 'd-menu' (Get-Popup 'Menu'); Pick 'Last 7 days'; Check 'the date field is there' { Find 'Filter by date' }
  Click-On 'feature'; Start-Sleep 1; "fields after a branch click: [$(Get-Value 'Filter by author')] [$(Get-Value 'Filter by path')]"; Shot 'e-branch'
  Type-Field 'Search text or hash' 'zzz'; Send-Key $h 0x0D; Check 'no commits' { (Texts2) -contains 'No commits match.' }; Shot 'f-none'
  Press 'Clear Filters'; Check 'clear' { Has 'Change line five' }; "clear button gone: $(-not (Find 'Clear Filters'))"; Press 'All'
  $hash = git -C $R rev-parse feature; Type-Field 'Search text or hash' $hash.Substring(0, 8); Check 'hash' { (Has 'Work on the feature') -and -not (Has 'Fix login [web]') }
  Send-Key $h 0x74; Start-Sleep 1; "after F5: only the hash $((Has 'Work on the feature') -and -not (Has 'Fix login [web]'))"
  Press 'Clear Filters'; Check 'all rows again' { Has 'Change line five' }; Click-On 'Change line five'; Start-Sleep 1; Type-Field 'Filter by author' 'bob'; Check 'selection stays' { -not (Has 'Rename to third') -and (((Texts2) -join ' ') -match 'src|second.txt') }; Shot 'g-selected'
  Press 'Hide'; Check 'a closed log has no filters' { -not (Find 'Filter by author') }; Press 'Show'; "again: [$(Get-Value 'Filter by author')]"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
