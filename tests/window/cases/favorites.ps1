param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; [IO.File]::WriteAllText("$R\a.txt", "a`n"); G add -A; G commit -qm base
foreach ($name in 'a', 'c', 'z') { G branch $name }
$file = "$R\.git\git-client-lite.txt"
function Stored { if (Test-Path $file) { ([IO.File]::ReadAllLines($file) -match 'star=') -join ',' } else { 'no file' } }
function Open-Branches { Press 'Branch'; $script:menu = Get-Root (Wait-Popup 'Menu') }
function Stars { (All (Is $A::ControlTypeProperty $Types::CheckBox) $menu | % { "$($_.Current.Name -replace 'Favorite ')=$($_.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState)" }) -join ' ' }
function Star($name) { Send-Click (Find "Favorite $name" $menu) 7 -handle (Get-Popup 'Menu') }
function Close-Menu { Send-Key (Get-Popup 'Menu') 0x1B; Check 'the menu is closed' { (Get-Popup 'Menu') -eq $z } }
try {
  Start-Lite $R; Check 'branches' { Has 'z' }; Check 'no file without a use' { (Stored) -eq 'no file' }
  Open-Branches; Check 'main is a favorite' { (Stars) -eq 'main=On a=Off c=Off z=Off' }; Shot 'a-menu' (Get-Popup 'Menu')
  Star 'z'; Check 'z has a star, and the menu is open' { (Stars) -eq 'main=On a=Off c=Off z=On' }; Check 'stored' { (Stored) -eq 'star=refs/heads/z' }; Close-Menu
  Open-Branches; Check 'favorites come first' { (Stars) -eq 'main=On z=On a=Off c=Off' }; Shot 'b-first' (Get-Popup 'Menu')
  # With a filter, the star belongs to another position. Space changes the star of the selected branch.
  [T]::Type((Get-Popup 'Menu'), 'mai'); Check 'filtered' { (Stars) -eq 'main=On' }; [T]::Key((Get-Popup 'Menu'), 0x20); Check 'Space removes the star' { (Stars) -eq 'main=Off' }; Check 'stored too' { (Stored) -eq 'no_star=refs/heads/main,star=refs/heads/z' }; Close-Menu
  Check 'the log has the order' { ((Rows) -match '^(main|a|c|z)$' -join ' ') -like 'z*a*c*main*' }; Shot 'c-log'
  Right-Ref 'z'; Pick 'Rename...'; Dialog 'Rename Branch' 'y' 'Rename'; Check 'renamed' { Has 'y' }; Check 'the star moved' { (Stored) -eq 'no_star=refs/heads/main,star=refs/heads/y' }
  Right-Ref 'c'; Pick 'Mark as Favorite'; Check 'c has a star' { (Stored) -like '*star=refs/heads/c*' }; Check 'the log has the star' { ((Rows) -match '^(main|a|c|y)$' -join ' ') -like 'c*y*a*main*' }; Right-Ref 'c'; Pick 'Remove from Favorites'; Check 'c has no star' { (Stored) -like '*no_star=refs/heads/c*' }
  Open-Branches; Press 'Merge into Current...' $menu; $script:menu = Get-Root (Wait-Popup 'Menu'); Check 'the merge menu has the order' { (Stars) -eq 'y=On a=Off c=Off' }; Close-Menu
  G branch -D y; Send-Key $h 0x74; Check 'the star is gone' { (Stored) -eq 'no_star=refs/heads/c,no_star=refs/heads/main' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
