param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$T = "$Out\r$(Get-Random)"; New-Item -ItemType Directory "$T\plain", "$T\work" | Out-Null
$R = "$T\source"; git init -q -b main $R; G config user.name T; G config user.email t@example.invalid; [IO.File]::WriteAllText("$R\a.txt", "one`n"); G add -A; G commit -qm 'First commit'
[IO.File]::WriteAllText("$T\plain\note.txt", "x`n")
$url = 'file:///' + $R.Replace('\', '/'); $env:GIT_CONFIG_GLOBAL = "$T\cfg"; "[init]`n`tdefaultBranch = main`n[safe]`n`tdirectory = *" | Out-File $env:GIT_CONFIG_GLOBAL -Encoding ascii
function Set-Value($name, $text, $root) { $c = New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name)), (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::Edit))); $root.FindFirst($Scope::Descendants, $c).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 300 }
function Select-Folder($path) { # The folder dialog of Windows
  [void](Until { (Titles) -match 'Select Folder|Browse' }); $w = [U]::Windows($p.Id) | ? { $_ -match 'Select Folder|Browse' } | Select-Object -First 1; "folder dialog: $w"
  $d = [IntPtr][long]($w.Split('|')[0]); [void](Until { [D]::GetDlgItem($d, 1152) -ne $z }); Start-Sleep -Milliseconds 500
  [void][D]::SendMessage([D]::GetDlgItem($d, 1152), 0xC, $z, $path); Start-Sleep -Milliseconds 300; [void][D]::PostMessage([D]::GetDlgItem($d, 1), 0xF5, $z, $z) }
Add-Type 'using System; using System.Runtime.InteropServices; public static class D { [DllImport("user32")] public static extern IntPtr GetDlgItem(IntPtr h, int id); [DllImport("user32", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l); [DllImport("user32")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); }'
try {
  Start-Lite "$T\plain"; Check 'start screen' { (Find 'Clone...') -and (Find 'Create Repository...') }; Shot 'start'
  Press 'Clone...'; $d = Wait-Popup 'Clone Repository'; Shot 'clone-empty' $d
  $b1 = Get-Root $d; "fields: $((Texts $d) -join ' | ')"; [T]::Type($d, 'abc/xyz'); Start-Sleep -Milliseconds 400; "name from the URL: $((Texts $d) -join ' | ')"
  Set-Value 'URL' "$url-gone" $b1; Set-Value 'Parent folder' "$T\work" $b1; Set-Value 'New folder' 'copy' $b1; Shot 'clone' $d; Press 'Clone' $b1; Dialog 'Clone failed' $null 'Close'; "said: $($said -replace '\s+', ' ')"
  $d = Wait-Popup 'Clone Repository'; "values stay: $((Texts $d) -join ' | ')"; "folder left: $(Test-Path "$T\work\copy")"; Set-Value 'URL' $url (Get-Root $d); Press 'Clone' (Get-Root $d); Check 'clone is open' { Has 'First commit' }; Shot 'cloned'
  $R = "$T\work\copy"; Press 'Repository'; "menu: $(Items)"; Shot 'menu' (Get-Popup 'Menu'); Pick 'Manage Remotes...'; $d = Wait-Popup 'Git Remotes'; Shot 'remotes' $d
  Press 'Edit...' (Get-Root $d); $d = Wait-Popup 'Edit Remote'; Set-Value 'Name' 'Origin' (Get-Root $d); Press 'Save' (Get-Root $d); Dialog 'Edit Remote failed' $null 'Close'; "said: $($said -replace '\s+', ' ')"
  $d = Wait-Popup 'Edit Remote'; Set-Value 'Name' 'company' (Get-Root $d); Press 'Save' (Get-Root $d); $d = Wait-Popup 'Git Remotes'; Check 'renamed' { (G remote) -eq 'company' }; "upstream: $(G rev-parse --abbrev-ref '@{upstream}')"
  Press 'Add...' (Get-Root $d); $d = Wait-Popup 'Add Remote'; Shot 'add' $d; Set-Value 'Name' 'second' (Get-Root $d); Set-Value 'URL' 'https://sam:secret@localhost:1/x' (Get-Root $d); Press 'Save' (Get-Root $d); Dialog 'Fetch Remote failed' $null 'Close'; "said: $($said -replace '\s+', ' ')"
  $d = Wait-Popup 'Git Remotes'; Shot 'two' $d; Check 'remote stays' { (G remote) -eq 'company|second' }; Check 'the password is hidden' { -not (((Texts2 (Get-Root $d)) + (Texts $d)) -match 'secret') }; Send-Key $d 0x28; Start-Sleep -Milliseconds 300; Press 'Edit...' (Get-Root $d); $d = Wait-Popup 'Edit Remote'; "edited: $((Texts $d) -join ' | ')"; Set-Value 'URL' $url (Get-Root $d); Press 'Save' (Get-Root $d); $d = Wait-Popup 'Git Remotes'; Check 'fetched' { (G branch -r) -match 'second/main' }
  Press 'Remove...' (Get-Root $d); Dialog 'Remove the remote second?' $null 'Remove'; "said: $($said -replace '\s+', ' ')"; $d = Wait-Popup 'Git Remotes'; Check 'removed' { (G remote) -eq 'company' }; Send-Key $d 0x1B; Check 'closed' { (Get-Popup 'Git Remotes') -eq $z }
  Press 'Repository'; Pick 'Create Repository...'; Select-Folder "$T\plain"; $R = "$T\plain"; Check 'created' { Test-Path "$T\plain\.git" }; Check 'file is unversioned' { Has 'note.txt' }; Shot 'created'
  "note: $([IO.File]::ReadAllText("$T\plain\note.txt").Trim()), dialogs: $(Titles)"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
