param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 640 60
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; New-Item -ItemType Directory "$R\web\css" | Out-Null
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
foreach ($name in 'Login.java', 'notes.txt', 'web/login.css', 'web/css/a.css') { Put $name "one`n" }
G add -A; G commit -qm base; G switch -qc side; Put 'notes.txt' "side`n"; G commit -qam side; G switch -q main
foreach ($name in 'Login.java', 'notes.txt', 'web/login.css', 'web/css/a.css') { Put $name "two`n" }; Put 'new.txt' "new`n"
$file = "$R\.git\git-client-lite.txt"
# The rows of the tab with their checks. The log below it has other rows.
function Tab { (All (New-Object Windows.Automation.AndCondition((Is $A::ControlTypeProperty $Types::CheckBox), (New-Object Windows.Automation.NotCondition((Is $A::NameProperty 'Amend'))))) | % { ($_.Current.Name -replace 'Include ') + $(if ($_.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq 'On') { '+' } else { '-' }) }) -join ' ' }
function Name-List($title, $name, $button) { Dialog $title $null $null; $d = Get-Popup $title; (Get-Root $d).FindFirst($Scope::Descendants, (Is $A::ControlTypeProperty $Types::Edit)).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($name); Press $button (Get-Root $d) }
function Commit-It($message) { Set-Value 'Commit message' $message; Press-Last 'Commit' 0; Check "commit $message" { (G log -1 --format=%s) -eq $message } }
function Files-Of { G show --name-only --format= HEAD }
try {
  Start-Lite $R; Check 'one list' { (Tab) -eq 'Changes+ web+ css+ a.css+ login.css+ Login.java+ notes.txt+ Unversioned Files- new.txt-' }; Check 'nothing is stored' { -not (Test-Path $file) }
  Send-Click (Row 'Login.java') 200 -Right; Pick 'Move to Another Changelist...'; Pick 'New Changelist...'; Name-List 'New Changelist' 'changes' 'Create'; Check 'the name is in use' { (Texts (Get-Popup 'New Changelist')) -contains 'A changelist with this name exists.' }; Name-List 'New Changelist' 'Login fix' 'Create'
  Check 'two lists' { (Tab) -eq 'Changes (active)+ web+ css+ a.css+ login.css+ notes.txt+ Login fix- Login.java- Unversioned Files- new.txt-' }; Shot 'a-lists'
  Send-Click (Row 'web') 200 -Right; Pick 'Move to Another Changelist...'; Pick 'Login fix'; Check 'a folder moved' { (Tab) -eq 'Changes (active)+ notes.txt+ Login fix- web- css- a.css- login.css- Login.java- Unversioned Files- new.txt-' }
  Send-Click (Row 'Login fix') 200 -Right; Shot 'b-menu' (Wait-Popup 'Menu'); Pick 'Set Active Changelist'; Check 'the other list is active' { (Tab) -eq 'Login fix (active)+ web+ css+ a.css+ login.css+ Login.java+ Changes- notes.txt- Unversioned Files- new.txt-' }; Shot 'c-active'
  # The start of the app
  $before = Tab; Close-Window; Check 'closed' { $p.HasExited }; Start-Lite $R; Check 'the lists are back' { (Tab) -eq $before }
  Commit-It 'login'; Check 'only its files' { (Files-Of) -eq 'Login.java|web/css/a.css|web/login.css' }; Check 'the active list stays' { (Tab) -eq 'Login fix (active)- Changes- notes.txt- Unversioned Files- new.txt-' }
  # A new change goes to the active list.
  Put 'Login.java' "three`n"; Send-Key $h 0x74; Check 'a new change' { (Tab) -like 'Login fix (active)+ Login.java+ Changes- notes.txt-*' }
  # A merge has no lists, and keeps them.
  $before = Tab; G stash -q; G commit -q --allow-empty -m x; Put 'notes.txt' "main`n"; G commit -qam main; G merge side; Send-Key $h 0x74; Check 'a merge has no lists' { (Has 'Conflicts') -and -not (Has 'Login fix (active)') }; Shot 'd-merge'
  G merge --abort; Send-Key $h 0x74; Check 'the lists are still there' { (Has 'Login fix (active)') -and (Has 'Changes') }
  Put 'notes.txt' "four`n"; Put 'Login.java' "four`n"; Send-Key $h 0x74; Check 'changes' { (Tab) -eq 'Login fix (active)+ Login.java+ notes.txt+ Changes- Unversioned Files- new.txt-' }
  Send-Click (Row 'notes.txt') 200 -Right; Pick 'Move to Another Changelist...'; Pick 'Changes'; Check 'moved back' { (Tab) -eq 'Login fix (active)+ Login.java+ Changes- notes.txt- Unversioned Files- new.txt-' }
  Send-Click (Row 'Changes') 200 -Right; Pick 'Rename Changelist...'; Name-List 'Rename Changelist' 'Work' 'Rename'; Check 'renamed' { Has 'Work' }
  Send-Click (Row 'Work') 200 -Right; Pick 'Set Active Changelist'; Check 'Work is active' { (Tab) -eq 'Work (active)+ notes.txt+ Login fix- Login.java- Unversioned Files- new.txt-' }; Commit-It 'work'; Check 'only notes' { (Files-Of) -eq 'notes.txt' }
  # A new list replaces the rows, and a click on an old row is lost.
  Check 'the list after the commit' { (Tab) -like 'Work (active)- Login fix-*' }; Toggle 'Include Login fix'; Commit-It 'last'; Check 'a commit removes the empty list' { (Tab) -eq 'Unversioned Files- new.txt-' }
  Put 'notes.txt' "five`n"; Put 'Login.java' "five`n"; Send-Key $h 0x74; Check 'both' { Has 'Login.java' }; Send-Click (Row 'notes.txt') 200 -Right; Pick 'Move to Another Changelist...'; Pick 'New Changelist...'; Name-List 'New Changelist' 'Tmp' 'Create'; Check 'Tmp' { Has 'Tmp' }
  # A damaged file hides no change.
  [IO.File]::WriteAllText($file, ([IO.File]::ReadAllText($file) -replace 'list=1 ', "list`0")); Send-Key $h 0x74; Check 'all changes are visible' { (Has 'Login.java') -and (Has 'notes.txt') -and -not (Has 'Tmp') }
  Send-Click (Row 'Work') 200 -Right; Pick 'New Changelist...'; Name-List 'New Changelist' 'Gone' 'Create'; Check 'an empty list is visible' { Has 'Gone' }; Send-Click (Row 'Gone') 200 -Right; Pick 'Delete Changelist'; Check 'deleted' { -not (Has 'Gone') }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
