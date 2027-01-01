param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing
$R = "$Out\r$(Get-Random)"; git init -q -b main $R; $State = "$env:APPDATA\git-client-lite\state.txt"
$lines = 1..120 | % { "int line$_ = $_; // note" }; [IO.File]::WriteAllText("$R\a.rs", ($lines -join "`n") + "`n"); G add -A; G commit -qm base
$lines[59] = 'int changed = 1;'; $lines[79] = 'int other = 2;'; [IO.File]::WriteAllText("$R\a.rs", ($lines -join "`n") + "`n")
# Counts the colors at some points of a picture.
function Colors($name, $handle = $h) {
  Shot $name $handle; $b = New-Object Drawing.Bitmap "$Out\$name.png"; $n = @{}
  for ($x = 3; $x -lt $b.Width; $x += 7) { for ($y = 3; $y -lt $b.Height; $y += 5) { $n[$b.GetPixel($x, $y).Name.Substring(2)]++ } }; $b.Dispose(); $n
}
# A single white point can also be in a checkbox.
function Is-Color($name, $color, $handle = $h) { (Colors $name $handle)[$color] -gt 60 }
function Title-Is($name, $light) { $b = New-Object Drawing.Bitmap "$Out\$name.png"; $c = $b.GetPixel($b.Width / 2, 8).R; $b.Dispose(); ($c -gt 128) -eq $light }
function Set-Theme($entry) {
  Press 'Repository'; Pick 'Settings...'; $d = Wait-Popup 'Settings'; $box = All (Is $A::NameProperty 'Theme') (Get-Root $d) | ? { $_.Current.ControlType -eq $Types::ComboBox }
  Send-Click $box 200 -handle $d; Shot "box-$($entry.Split(' ')[0])" $d; $e = All (Is $A::NameProperty $entry) (Get-Root $d) | Select-Object -Last 1; Send-Click $e 40 -handle $d
  Press 'OK' (Get-Root $d); Check "settings closed for $entry" { (Get-Popup 'Settings') -eq $z }; Start-Sleep -Milliseconds 300
}
function Place { Panes; '{0}/{1}/{2}' -f (Sel $b[1]), [S]::SendMessage($b[1], 2152, $z, $z), [S]::SendMessage($b[1], 2006, $z, $z) }
$dark = '2b2d30', '1e1f22', '385570'; $light = 'f7f8fa', 'ffffff', 'd8e6f8'
function All-In($name, $has, $not) { $c = Colors $name; -not ($has | ? { $c[$_] -lt 60 }) -and -not ($not | ? { $c[$_] -gt 60 }) }
try {
  Start-Lite $R; Check 'list' { Has 'a.rs' }; Click-On 'a.rs' -Dx 200; Check 'diff' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -gt 100 }; Start-Sleep 1
  Check 'dark at the start' { (All-In 'a-dark' $dark $light) -and (Title-Is 'a-dark' $false) }
  $second = $p; $h1 = $h; Start-Lite $R; $other = $p; $h2 = $h; $p = $second; $h = $h1; Start-Sleep 1
  Panes; [void][S]::SendMessage($b[1], 2024, [IntPtr]61, $z); Send-Text $b[1] 'Q'; [void][S]::PostMessage($b[1], 0x100, [IntPtr]0x10, $z); $before = Place
  Set-Theme 'Light'; Check 'light' { (All-In 'b-light' $light $dark) -and (Title-Is 'b-light' $true) }; $after = Place; "place: $before, $after"; Check 'the place stays' { $before -eq $after } 300
  Check 'stored' { (Get-Content $State) -contains 'theme=light' }
  [void][S]::SendMessage($b[1], 2176, $z, $z); Check 'Undo works' { (Place).Split('/')[2] -eq [string]([int]$before.Split('/')[2] - 1) }
  foreach ($v in @(@('Repository', 'About Git Client Lite', 'Close'), @('Repository', 'Clone...', 'Cancel'))) { Press $v[0]; Shot "c-menu" (Wait-Popup 'Menu'); Pick $v[1]; $title = if ($v[1] -eq 'Clone...') { 'Clone Repository' } else { $v[1] }; $d = Wait-Popup $title; Check "$title is light" { Is-Color "d-$($v[2])" 'f7f8fa' $d }; Check 'and not dark' { -not (Is-Color "d-$($v[2])" '2b2d30' $d) } 300; Press $v[2] (Get-Root $d) }
  Press 'Commit Options'; $d = Wait-Popup 'Commit Options'; Check 'options are light' { Is-Color 'e-options' 'f7f8fa' $d }; Press 'Cancel' (Get-Root $d)
  # Windows tells all windows about a change. The theme of the user wins.
  [void][S]::SendMessage($h, 0x1A, $z, $z); Start-Sleep -Milliseconds 500; Check 'still light' { All-In 'f-message' $light $dark }
  # A second window does not write its old theme.
  Close-Window $h2; [void]$other.WaitForExit(4000); Check 'still stored' { (Get-Content $State) -contains 'theme=light' } 300
  Close-Window; [void]$p.WaitForExit(4000); Start-Lite $R; Check 'list again' { Has 'a.rs' }; Click-On 'a.rs' -Dx 200; Check 'light after a restart' { (All-In 'g-restart' $light $dark) -and (Title-Is 'g-restart' $true) }
  Click-On 'base' -Dx 200; Start-Sleep 1; Shot 'h-log'
  Set-Theme 'Dark'; Check 'dark again' { (All-In 'i-dark' $dark $light) -and (Title-Is 'i-dark' $false) }; [void][S]::SendMessage($h, 0x1A, $z, $z); Start-Sleep -Milliseconds 500; Check 'still dark' { All-In 'j-message' '2b2d30' 'f7f8fa' }
  Set-Theme 'Sync with Windows'; $value = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize').AppsUseLightTheme
  $want = if ($value -eq 0) { '2b2d30' } else { 'f7f8fa' }; Check "as Windows ($value)" { All-In 'k-windows' $want @() }; Check 'stored as windows' { (Get-Content $State) -contains 'theme=windows' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { if ($other -and -not $other.HasExited) { Stop-Process -Id $other.Id -Force }; Finish }
