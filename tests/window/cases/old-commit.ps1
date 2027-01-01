param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
# 6000 commits. The log loads 5000 at a time.
$text = New-Object Text.StringBuilder
foreach ($i in 1..6000) { $m = "Change $i"; [void]$text.Append("commit refs/heads/main`ncommitter T <t@example.invalid> $(1700000000 + $i) +0000`ndata $($m.Length)`n$m`nM 100644 inline f.txt`ndata $("$i".Length)`n$i`n") }
[IO.File]::WriteAllText("$Out\import.txt", $text); cmd /c "git -C `"$R`" fast-import --quiet < `"$Out\import.txt`""; G reset -q --hard
Set-Size 1200 800 330
Add-Content "$env:APPDATA\git-client-lite\state.txt" 'log_open=true' -Encoding ascii
function Message { (Texts $h) -join ' ' }
# The app scrolls the list below the last position of the mouse.
function Wheel { [void][S]::PostMessage($h, 0x20A, [IntPtr](-30000 * 65536), $z) }
try {
  Start-Lite $R; Check 'log' { Has 'Change 6000' }
  [void][S]::PostMessage($h, 0x200, $z, (Point-Of (Row 'Change 5995') 60)); Start-Sleep 1
  Check 'scroll to the end' { Wheel; Start-Sleep -Milliseconds 300; Has 'Change 1' } 30000; Mod-Click 'Change 2'; Check 'details' { (Message) -match 'Change 2\s' }; Shot 'selected'
  G commit -q --allow-empty -m 'New work'; Send-Key $h 0x74; Start-Sleep 3
  Check 'details stay after a refresh' { (Message) -match 'Change 2\s' } 1000; Shot 'refreshed'
  G commit -q --allow-empty -m 'More work'; Send-Key $h 0x74; Start-Sleep 3
  Check 'details stay after a second refresh' { (Message) -match 'Change 2\s' } 1000
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
