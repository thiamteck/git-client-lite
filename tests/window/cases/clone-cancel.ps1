param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$T = "$Out\r$(Get-Random)"; New-Item -ItemType Directory "$T\plain", "$T\work" | Out-Null
$R = "$T\source"; git init -q -b main $R; G config user.name T; G config user.email t@example.invalid; [IO.File]::WriteAllText("$R\a.txt", "one`n"); G add -A; G commit -qm 'First commit'
[IO.File]::WriteAllText("$T\plain\note.txt", "x`n")
$url = 'file:///' + $R.Replace('\', '/'); $env:GIT_CONFIG_GLOBAL = "$T\cfg"; "[init]`n`tdefaultBranch = main`n[safe]`n`tdirectory = *" | Out-File $env:GIT_CONFIG_GLOBAL -Encoding ascii
function Set-Value($name, $text, $root) { $c = New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name)), (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::Edit))); $root.FindFirst($Scope::Descendants, $c).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 300 }
# This server accepts a connection, and never answers.
$l = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback, 0); $l.Start(); $port = $l.LocalEndpoint.Port
function Start-Clone { Press 'Clone...'; $d = Wait-Popup 'Clone Repository'; $r = Get-Root $d; Set-Value 'URL' "git://127.0.0.1:$port/a" $r; Set-Value 'Parent folder' "$T\work" $r; Set-Value 'New folder' 'copy' $r; Press 'Clone' $r; Check 'clone runs' { (Find 'Cancel') -and (Test-Path "$T\work\copy\.git") } }
try {
  Start-Lite "$T\plain"; Start-Clone; Shot 'running'; Press 'Cancel'; Check 'folder is gone after a cancel' { -not (Test-Path "$T\work\copy") }; Start-Sleep 1; "dialogs: $(Titles)"
  Start-Clone; Close-Window; $d = Wait-Popup 'Stop the clone?'; Shot 'ask' $d; Press 'Cancel' (Get-Root $d); Check 'clone still runs' { (Test-Path "$T\work\copy\.git") -and -not $p.HasExited }
  Start-Sleep 1; Close-Window; Dialog 'Stop the clone?' $null 'Stop'; "said: $said"; Check 'app closed' { $p.HasExited }; Check 'folder is gone' { -not (Test-Path "$T\work\copy") }
  Check 'no Git command is left' { -not (Get-CimInstance Win32_Process -Filter "Name='git.exe'" | ? { $_.CommandLine -match "127.0.0.1:$port" }) }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { $l.Stop(); Finish }
