param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
[IO.File]::WriteAllText("$R\old-mac.txt", "one`rtwo`rthree`r"); git -C $R add old-mac.txt; git -C $R commit -q -m 'Special files'
function Margin-Click($line) { $m = { param($a, $c, $d) [S]::SendMessage($b[0], $a, [IntPtr]$c, [IntPtr]$d).ToInt64() }; [S]::Click($b[0], (& $m 2243 0 0) + 20, (& $m 2279 0 0) * ((& $m 2220 $line 0) - (& $m 2152 0 0)) + 5) }
function Y($name) { (Find $name).Current.BoundingRectangle.Y }
try {
  "width=1150`nheight=580`nlog_height=200`nlog_open=false`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  Start-Lite $R; Press 'Show Log'; Check '2 the first row is in view after a start with a closed log' { (Has 'Special files') -and [math]::Abs((Y 'Special files') - (Y 'All')) -lt 3 } 3000; Shot 'a'
  Click-On 'third.txt'; Start-Sleep 1; Press 'File'; Panes; Press 'Annotate'; Start-Sleep 1; Type-Field 'Filter by author' 'bob'; Check 'filter' { -not (Has 'Rename to third') }
  Margin-Click 0; Check 'details' { Has 'first [x].txt' }; git -C $R commit -q --allow-empty --author 'Bob Ray <bob@example.invalid>' -m 'Bob again'; Send-Key $h 0x74; Check 'new commit' { Has 'Bob again' }; Start-Sleep 1
  Check '4 the details stay after a refresh' { Has 'first [x].txt' } 1000
  Press 'Files'; Check 'files' { Has 'old-mac.txt' }; Click-On 'old-mac.txt'; Start-Sleep 1; Press 'Annotate'; Press 'Annotate'; Check 'message' { (Get-Popup 'No annotations') -ne $z }
  1..2 | % { [void][S]::PostMessage($h, 0x1C, [IntPtr]1, $z); Start-Sleep 1 }
  $n = @([U]::Windows($p.Id) | ? { $_ -like '*|No annotations' }).Count; "dialogs: $n"; Check '5 only one dialog' { $n -eq 1 } 200
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
