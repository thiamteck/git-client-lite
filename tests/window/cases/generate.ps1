param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 640 60
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
Put 'a.txt' "one`n"; Put 'b.txt' "one`n"; G add -A; G commit -qm 'feat: first'; $R2 = "$Out\other"; git clone -q $R $R2
$name = 'Generate Commit Message with Claude Code'; $stop = 'Cancel Commit Message'; $state = "$env:APPDATA\git-client-lite\state.txt"
function Message { Get-Value 'Commit message' }
function Is-On($button) { $e = Find $button; $e -and $e.Current.IsEnabled }
function Left($button) { (Find $button).Current.BoundingRectangle.X }
function Runs { @(Get-Content "$Claude\runs" -ErrorAction SilentlyContinue).Count }
function Folders { @(Get-ChildItem $env:TEMP -Directory -Filter 'git-client-lite-*' | ? { $_.Name -match '-\d+$' -and $_.Name -eq "git-client-lite-$($p.Id)" }).Count }
try {
  Start-Lite $R; Check 'no button without the program' { (Find 'Commit Message History') -and -not (Find $name) } 1500; Stop-Lite
  New-Claude 'feat: change a'; Start-Lite $R; Check 'the button' { Find $name }; Check 'off without a change' { -not (Is-On $name) } 300
  Check 'the order of IntelliJ' { (Left 'Amend') -lt (Left 'Commit Message History') -and (Left 'Commit Message History') -lt (Left $name) -and (Left $name) -lt (Left 'Commit Options') } 300
  Put 'a.txt' "two`n"; Send-Key $h 0x74; Check 'on with a change' { Is-On $name }
  # The pressed button keeps the mouse on the icon, because the real mouse is not there. The release is at another place.
  $at = Point-Of (Find $name) 100; [void][S]::PostMessage($h, 0x200, $z, $at); [void][S]::PostMessage($h, 0x201, [IntPtr]1, $at); Start-Sleep -Milliseconds 900; Shot 'e-name'; [void][S]::PostMessage($h, 0x200, [IntPtr]1, [IntPtr]0x50005); [void][S]::PostMessage($h, 0x202, $z, [IntPtr]0x50005); Start-Sleep -Milliseconds 300; Shot 'f-no-name'
  # The first use
  Press $name; Check 'the app asks first' { (Get-Popup 'Send the changes to Claude Code?') -ne $z }; Shot 'a-consent' (Get-Popup 'Send the changes to Claude Code?'); Dialog 'Send the changes to Claude Code?' $null 'Cancel'; Start-Sleep 1
  Check 'nothing ran' { (Runs) -eq 0 -and (Message) -eq '' -and -not (Select-String -Quiet 'agent_consent=true' $state) } 300
  Press $name; Dialog 'Send the changes to Claude Code?' $null 'Continue'; Check 'the message' { (Message) -eq 'feat: change a' }; Check 'the yes is stored' { Select-String -Quiet 'agent_consent=true' $state } 300
  Check 'one run with the change' { (Runs) -eq 1 -and (Get-Content "$Claude\input" -Raw) -match '\+two' -and (Get-Content "$Claude\input" -Raw) -match 'feat: first' } 300; Check 'no commit' { (G log -1 --format=%s) -eq 'feat: first' } 300; Shot 'b-message'
  # A text in the box
  New-Claude 'feat: second'; Press $name; Dialog 'Replace the message?' $null 'Cancel'; Start-Sleep 1; Check 'the text stays' { (Message) -eq 'feat: change a' -and (Runs) -eq 0 } 300
  Press $name; Dialog 'Replace the message?' $null 'Replace'; Check 'the text is replaced' { (Message) -eq 'feat: second' }
  # During a run
  Set-Value 'Commit message' ''; New-Claude 'feat: late' 3; Press $name; Check 'the stop button' { Find $stop }; Shot 'c-running'; Set-Value 'Commit message' 'mine'; Check 'the run ends' { Find $name } 15000; Check 'the typed text stays' { (Message) -eq 'mine' } 300
  Set-Value 'Commit message' ''; New-Claude 'feat: late' 20; Press $name; Press $stop; Check 'canceled' { Find $name } 3000; Start-Sleep 1; Check 'no text and no dialog' { (Message) -eq '' -and (Get-Popup "$name failed") -eq $z -and (Folders) -eq 0 } 5000
  # An error
  New-Claude 'Please run /login' 0 'true'; Press $name; Dialog 'Generate Commit Message failed' $null 'Close'; Check 'the error text' { $said -like '*Please run /login*' } 300; Check 'the box stays empty' { (Message) -eq '' } 300
  # An edit that is not on the disk yet
  New-Claude 'feat: edit'; Click-On 'a.txt'; Check 'the diff' { Panes; (Line $b[1]) -ge 0 }; Start-Sleep 1; Panes; [void][S]::PostMessage($b[1], 7, $z, $z); Send-Text $b[1] 'EDITED'; Press $name; Check 'the message of the edit' { (Message) -eq 'feat: edit' }; Check 'the edit is in the question' { (Get-Content "$Claude\input" -Raw) -match '\+.*EDITED' } 300
  # A commit during a run: the old answer must not be the next message.
  Set-Value 'Commit message' ''; Put 'b.txt' "two`n"; Send-Key $h 0x74; Check 'b is there' { Has 'b.txt' }; New-Claude 'feat: too late' 3; Press $name; Set-Value 'Commit message' 'by hand'; Press-Last 'Commit' 0; Check 'committed' { (G log -1 --format=%s) -eq 'by hand' }; Start-Sleep 5; Check 'the next message is empty' { (Message) -eq '' } 300
  # The list of files
  [IO.File]::WriteAllText($state, [IO.File]::ReadAllText($state).Replace('changes=diff', 'changes=files')); Stop-Lite; Put 'a.txt' "three`n"; New-Claude 'feat: list'; Start-Lite $R; Check 'on again' { Is-On $name }; Press $name; Check 'the message of the list' { (Message) -eq 'feat: list' }
  Check 'the agent sees a file' { (Get-Content "$Claude\names") -contains '1.diff' } 300; Check 'the question has no diff' { (Get-Content "$Claude\input" -Raw) -notmatch '\+three' } 300
  # Amend without another change
  G checkout -q a.txt; Send-Key $h 0x74; Check 'off again' { -not (Is-On $name) }; Toggle 'Amend'; Check 'on with Amend' { Is-On $name }; Toggle 'Amend'; Put 'a.txt' "four`n"; Send-Key $h 0x74; Check 'on once more' { Is-On $name }
  # The close of the window
  Set-Value 'Commit message' ''; New-Claude 'feat: late' 25; Press $name; Check 'it runs' { (Folders) -eq 1 -and (Get-Process ping -ErrorAction SilentlyContinue | ? { $_.Id -and (Get-CimInstance Win32_Process -Filter "ProcessId=$($_.Id)").CommandLine -like '*-n 26*' }) }
  Shot 'd-close'; Close-Window; Check 'closed' { $p.HasExited } 8000; Check 'the program and the folder are gone' { (Folders) -eq 0 -and -not (Get-CimInstance Win32_Process -Filter "Name='PING.EXE'" | ? { $_.CommandLine -like '*-n 26*' }) } 5000
  # Another repository during a run
  New-Claude 'feat: late' 4; Add-Content $state "recent=$R2" -Encoding ascii; Start-Lite $R; Check 'on for the switch' { Is-On $name }; Press $name; Check 'it runs again' { Find $stop }; [IO.File]::WriteAllText("$R2\a.txt", "x`n"); Press 'Repository'; Pick 'other'; Check 'the other repository' { (Titles) -like '*other - Git*' }; Start-Sleep 5; Check 'its box is empty' { (Message) -eq '' } 300
  # An open merge
  G switch -qc side HEAD; G checkout -q -- a.txt; Put 'a.txt' "side`n"; G commit -qam side; G switch -q main; Put 'a.txt' "main`n"; G commit -qam main; G merge side; Stop-Lite; Start-Lite $R; Check 'the merge' { Find 'Abort Merge...' }; Check 'off in a merge' { -not (Is-On $name) } 300
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
