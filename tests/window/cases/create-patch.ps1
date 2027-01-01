param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 700 120
$R = "$Out\r$(Get-Random)"; $Clean = "$R-clean"; git init -q -b main $R; New-Item -ItemType Directory "$R\web" | Out-Null
$copy = 'Copy as Patch to Clipboard'; $create = 'Create Patch...'; $checked = 'Create Patch from Checked Changes...'
function Put($name, $text, $encoding = (New-Object Text.UTF8Encoding $false)) { [IO.File]::WriteAllText("$R\$name", $text, $encoding) }
$middle = (1..9 | % { "line $_" }) -join "`n"
Put 'both.txt' "x`n$middle`nx`n"; Put 'one.txt' "one`n"; Put 'web/a.css' "a`n"; Put 'web/b.css' "b`n"; Put 'gbk.txt' "one`n"; G add -A; G commit -qm base
git clone -q $R $Clean
Put 'both.txt' "y`n$middle`ny`n"; Put 'one.txt' "two`n"; Put 'web/a.css' "aa`n"; Put 'web/b.css' "bb`n"; Put 'web/new.css' "new`n"; Put 'gbk.txt' "中文`n" ([Text.Encoding]::GetEncoding(936))
# The names and the changed lines of a patch, if Git accepts it for the clean clone.
function Changes($file) { $ErrorActionPreference = 'SilentlyContinue'; git -C $Clean apply --check $file 2>$null; if ($LASTEXITCODE) { return 'refused' }; (git -C $Clean apply --numstat $file | % { $_ -replace "`t", ' ' }) -join '|' }
function Save-Text($text) { [IO.File]::WriteAllText("$Out\clip.patch", $text, (New-Object Text.UTF8Encoding $false)); "$Out\clip.patch" }
# Runs the entry of the open menu, and returns what the patch on the clipboard changes.
function Copied { Use-Clipboard { Set-Clip 'before'; Pick $copy; [void](Until { (Get-Clip) -ne 'before' }); $script:clip = (Get-Clip) }; $script:got = Changes (Save-Text $clip) }
function Is-Off($entry) { $m = Wait-Popup 'Menu'; Start-Sleep -Milliseconds 300; $e = Find $entry (Get-Root $m); $script:off = $e -and -not $e.Current.IsEnabled; Send-Key $m 0x1B }
try {
  Start-Lite $R; Check 'files' { Has 'one.txt' }
  Send-Click (Row 'one.txt') 200 -Right; "menu: $(Items)"; Shot 'a-menu' (Get-Popup 'Menu'); Copied; Check 'a file' { $got -eq '1 1 one.txt' } 200; "$got"
  Send-Click (Row 'web') 200 -Right; Shot 'b-folder' (Wait-Popup 'Menu'); Copied; Check 'a folder' { $got -eq '1 1 web/a.css|1 1 web/b.css' } 200; "$got"
  Send-Click (Row 'new.css') 200 -Right; Copied; Check 'an unversioned file' { $got -eq '1 0 web/new.css' } 200; "$got"
  Send-Click (Row 'one.txt') 200 -Right; Pick $create; File-Dialog 'Save As' '1001' "$Out\one.patch"; Check 'the file is there' { Test-Path "$Out\one.patch" }; Check 'suggested name' { $suggested -like 'one.txt*' } 200; "$suggested"; Check 'file' { (Changes "$Out\one.patch") -eq '1 1 one.txt' } 200
  # A text that is not UTF-8
  Send-Click (Row 'gbk.txt') 200 -Right; Use-Clipboard { Set-Clip 'before'; Pick $copy; Dialog 'No patch on the clipboard' $null 'Close'; Check 'the clipboard stays' { (Get-Clip) -eq 'before' } 200 }; "said: $said"
  Send-Click (Row 'gbk.txt') 200 -Right; Pick $create; File-Dialog 'Save As' '1001' "$Out\gbk.patch"; Check 'the file is there' { Test-Path "$Out\gbk.patch" }; git -C $Clean apply "$Out\gbk.patch"; Check 'the same bytes' { [Convert]::ToBase64String([IO.File]::ReadAllBytes("$Clean\gbk.txt")) -eq [Convert]::ToBase64String([IO.File]::ReadAllBytes("$R\gbk.txt")) } 200; git -C $Clean checkout -q .
  # A file with equal blocks in two lists, and an edit that is not saved yet
  Click-On 'both.txt' -Dx 200; Check 'diff' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 12 }; Start-Sleep 1
  [void][S]::SendMessage($b[1], 2024, [IntPtr]10, $z); [void][S]::PostMessage($b[1], 0x7B, $b[1], [IntPtr]-1); Pick 'Move to Another Changelist...'; Pick 'New Changelist...'; $d = Wait-Popup 'New Changelist'; (Get-Root $d).FindFirst($Scope::Descendants, (Is $A::ControlTypeProperty $Types::Edit)).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('Fix'); Press 'Create' (Get-Root $d); Check 'two lists' { Has 'Fix' }
  $rows = @(All (New-Object Windows.Automation.AndCondition((Is $A::NameProperty 'both.txt'), (Is $A::ControlTypeProperty $Types::ListItem)))); "rows: $($rows.Count)"; Shot 'c-lists'
  Send-Click $rows[1] 200 -Right; Copied; Check 'the row of Fix' { $got -eq '1 1 both.txt' -and $clip -match '@@ -[78],\d' } 200; "$got"
  Send-Click (Row 'Fix') 200 -Right; Shot 'd-list' (Wait-Popup 'Menu'); Copied; Check 'the list Fix' { $got -eq '1 1 both.txt' -and $clip -match '@@ -[78],\d' } 200
  Send-Click $rows[0] 200 -Right; Copied; Check 'the row of Changes' { $got -eq '1 1 both.txt' -and $clip -match '@@ -1,' } 200; "$got"
  Put 'gbk.txt' "one`n"; Send-Key $h 0x74; Check 'no GBK' { -not (Has 'gbk.txt') }
  Click-On 'one.txt' -Dx 200; Check 'one' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 2 }; Start-Sleep 1; [void][S]::SendMessage($b[1], 2024, $z, $z); Send-Text $b[1] 'Q'
  Press 'Repository'; "menu: $(Items)"; Shot 'e-menu' (Get-Popup 'Menu'); Copied; Check 'the checked changes' { $got -eq '1 1 both.txt|1 1 one.txt|1 1 web/a.css|1 1 web/b.css' -and $clip -match '\+Qtwo' -and $clip -notmatch '@@ -[78],' } 200; "$got"
  Set-Value 'Commit message' "Fix: a/b`nMore"; Press 'Repository'; Pick $checked; File-Dialog 'Save As' '1001' "$Out\checked.patch"; Check 'the file is there' { Test-Path "$Out\checked.patch" }; Check 'name from the message' { $suggested -like 'Fix a b*' } 200; Check 'nothing is staged' { -not (G diff --cached --name-only) } 200
  Toggle 'Include Changes (active)'; Check 'nothing is checked' { Press 'Repository'; Is-Off $checked; $off } 3000
  # Commits
  G stash -q; G switch -qc side; Put 'one.txt' "side`n"; G commit -qam 'Side change'; G switch -q main; Put 'web/a.css' "main`n"; G commit -qam 'Main change'; G merge -q -m 'A merge' side; Send-Key $h 0x74; Check 'merge' { Has 'A merge' }
  Click-On 'Side change' -Right; Shot 'f-commit' (Wait-Popup 'Menu'); Copied; Check 'a commit' { $got -eq '1 1 one.txt' -and $clip -match 'Subject: \[PATCH\] Side change' } 200; "$got"
  Click-On 'A merge' -Right; Is-Off $create; Check 'off for a merge' { $off } 200
  # A conflict
  G switch -qc other HEAD~1; Put 'one.txt' "other`n"; G commit -qam other; G merge side; Send-Key $h 0x74; Check 'conflict' { Has 'Conflicts' }; Send-Click (Row 'one.txt') 200 -Right; Is-Off $create; Check 'off for a conflict' { $off } 200; Press 'Repository'; Is-Off $checked; Check 'off during a merge' { $off } 200
  Click-On 'Side change' -Right; Copied; Check 'a commit during a merge' { $clip -match 'Side change' } 200
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
