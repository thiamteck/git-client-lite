param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 640 60
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; New-Item -ItemType Directory "$R\web", "$R\many" | Out-Null
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
$names = @('Login.java', 'notes.txt', 'web/login.css', 'web/site.css') + (10..49 | % { "many/f$_.txt" })
foreach ($name in $names) { Put $name "one`n" }
G add -A; G commit -qm base
foreach ($name in $names[0..3]) { Put $name "two`n" }; Put 'new.txt' "new`n"
$file = "$R\.git\git-client-lite.txt"; Put '.git/git-client-lite.txt' "list=0 Changes`nlist=1 Fix`nlist=2 Zoo`nactive=0`n"
function Tab { (Rows | Select-Object -First 12) -join ' ' }
function Lists-Of { (Get-Content $file | ? { $_ -match '^file=' }) -join '|' }
Add-Type -AssemblyName System.Drawing
# Tells if a row has the blue bar of the target at its left edge.
function Has-Bar($name) {
  Shot 'bar'; $r = (Row $name).Current.BoundingRectangle; $w = (Get-Root).Current.BoundingRectangle
  # The picture has the frame of the window, and the rectangles do not.
  $image = [Drawing.Bitmap]::FromFile("$Out\bar.png"); $side = ($image.Width - $w.Width) / 2; $top = $image.Height - $w.Height - $side
  try { $image.GetPixel($side + $r.X - $w.X + 1, $top + $r.Y - $w.Y + $r.Height / 2).B -gt 200 } finally { $image.Dispose() }
}
try {
  Start-Lite $R; $all = 'Changes (active) web login.css site.css Login.java notes.txt Fix Zoo Unversioned Files new.txt*'; Check 'three lists' { (Tab) -like $all }
  Send-Drag (Row 'Login.java') (Row 'Login.java') 3; Check 'a small move is a click' { (Tab) -like $all }
  Send-Drag (Row 'Login.java') (Row 'Fix') -Hold; Shot 'a-drag'; Drop-It; $one = 'Changes (active) web login.css site.css notes.txt Fix Login.java Zoo*'
  Check 'a file moved' { (Tab) -like $one }; Check 'the list is stored' { (Lists-Of) -like '*file=1 Login.java*' }
  Send-Drag (Row 'notes.txt') (Row 'Zoo') -Hold; Send-Key $h 0x1B; Drop-It; Start-Sleep 1; Check 'Esc cancels' { (Tab) -like $one }
  Send-Drag (Row 'notes.txt') (Row 'Unversioned Files'); Start-Sleep 1; Check 'no target' { (Tab) -like $one }
  Send-Drag (Row 'new.txt') (Row 'Fix'); Start-Sleep 1; Check 'an unversioned file stays' { (Tab) -like $one }
  Send-Drag (Row 'web') (Row 'Login.java'); Check 'a folder moved onto a file' { (Tab) -like 'Changes (active) notes.txt Fix web login.css site.css Login.java Zoo*' }
  # A closed list
  Send-Click (Row 'Fix') 12; Check 'closed list' { (Tab) -like 'Changes (active) notes.txt Fix Zoo*' }
  Send-Drag (Row 'notes.txt') (Row 'Fix'); Check 'a drop on a closed list' { (Tab) -like 'Changes (active) Fix Zoo*' }; Send-Click (Row 'Fix') 12
  Check 'all files are there' { (Tab) -like 'Changes (active) Fix web login.css site.css Login.java notes.txt Zoo*' }
  # The checkbox and the menu still work. Only the active list is checked.
  Toggle 'Include Login.java'; Check 'a checkbox' { (Find 'Include Login.java').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq 'On' }
  Send-Click (Row 'Login.java') 200 -Right; Check 'a menu' { (Items) -like '*Move to Another Changelist*' }; Send-Key (Get-Popup 'Menu') 0x1B
  # The menu belongs to the row of the press, also if the mouse slips to another row.
  $from = Point-Of (Row 'notes.txt') 160; $to = Point-Of (Row 'Zoo') 160
  foreach ($m in (0x200, 0, $from), (0x204, 2, $from), (0x200, 2, $to), (0x205, 0, $to)) { [void][S]::PostMessage($h, $m[0], [IntPtr]$m[1], $m[2]); Start-Sleep -Milliseconds 200 }
  Check 'the menu of the pressed row' { (Items) -like '*Move to Another Changelist*' } 2000; Send-Key (Get-Popup 'Menu') 0x1B
  # The file changes back while the user drags it.
  Send-Drag (Row 'notes.txt') (Row 'Zoo') -Hold; Check 'the target has a bar' { Has-Bar 'Zoo' }; Put 'notes.txt' "one`n"; [T]::Key($h, 0x74); Check 'the file is gone' { -not (Has 'notes.txt') }; Check 'the bar follows the rows' { -not (Has-Bar 'Unversioned Files') } 2000; Drop-It; Start-Sleep 1; Check 'nothing else moved' { (Tab) -like 'Changes (active) Fix web login.css site.css Login.java Zoo Unversioned*' }
  # A list that is longer than the tab: the rows scroll, and the first row leaves the view.
  foreach ($name in $names[4..43]) { Put $name "two`n" }; Send-Key $h 0x74; Check 'many files' { Has 'f10.txt' }
  Send-Drag (Row 'f10.txt') (Row 'f10.txt') 2000 -Hold
  Check 'the rows scroll' { (Rows) -contains 'Zoo' } 15000; Check 'the first row is not in the view' { -not (Has 'f10.txt') }; Start-Sleep 1
  $script:dropAt = Point-Of (Row 'Login.java') 160; [void][S]::PostMessage($h, 0x200, [IntPtr]1, $dropAt); Start-Sleep -Milliseconds 300; Shot 'b-scrolled'; Drop-It
  Check 'the file of the start moved' { (Lists-Of) -like '*file=1 many/f10.txt*' -and (Lists-Of) -like '*file=0 many/f11.txt*' }
} catch { $script:bad++; "note: $_ $($_.ScriptStackTrace)" } finally { Finish }
