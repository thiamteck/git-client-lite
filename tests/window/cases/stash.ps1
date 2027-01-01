param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; $ErrorActionPreference = 'Continue'
function W($f, $t) { [void](New-Item -ItemType Directory -Force (Split-Path "$R\$f")); [IO.File]::WriteAllText("$R\$f", $t) }
function D($f) { try { if (Test-Path "$R\$f") { [IO.File]::ReadAllText("$R\$f") -replace "`n", '|' } else { '(none)' } } catch { '(busy)' } }
function L { G stash list '--format=%gs' }
function On($name) { (Find $name).Current.IsEnabled }
function Off-Option { $d = Get-Popup 'Stash Changes'; (Find 'Include unversioned files' (Get-Root $d)).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep -Milliseconds 300 }
git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; G config core.autocrlf false
W a.txt "1`n2`n3`n"; W src/b.txt "b`n"; G add .; G commit -qm base
try { "width=1150`nheight=640`nlog_height=150`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  Start-Lite $R; Check 'log' { Has 'base' }; Click-On 'base'; Click-On 'Stash'; Check 'empty' { (Texts2) -contains 'No stashes.' }; "button off without changes: $(-not (On 'Stash Changes...'))"; Shot 'empty'
  W a.txt "1`nmine`n3`n"; W src/new.txt "new`n"; Click-On 'All'; Send-Key $h 0x74; Check 'button on' { On 'Stash Changes...' }
  Press 'Stash Changes...'; Check 'dialog' { (Get-Popup 'Stash Changes') -ne $z }; Shot 'dialog' (Get-Popup 'Stash Changes'); Dialog 'Stash Changes' 'my work' 'Stash'; "said: $said"
  Check 'stashed' { (L) -eq 'On main: my work' -and (Has 'my work') }; "disk: [$(G status --porcelain)] new: $(D src/new.txt)"
  Click-On 'my work'; Check 'files' { (Has 'a.txt') -and (Has 'src/new.txt') }; "rows: $((Rows) -join ' | ')"
  Click-On 'a.txt'; Check 'diff' { (Texts2) -match '^a\.txt \(' }; Shot 'diff'; Click-On 'src/new.txt'; Check 'new file' { (Texts2) -match '^src/new\.txt \(' }; Shot 'new'
  Right-Ref 'my work'; "menu: $(Items)"; Pick 'Apply'; Check 'applied' { (D a.txt) -eq '1|mine|3|' -and (D src/new.txt) -eq 'new|' }; "kept: $(L)"; Start-Sleep -Milliseconds 600
  Right-Ref 'my work'; Pick 'Apply'; Dialog 'Apply failed' '' 'Close'; "said: $said"; "still: $(D a.txt)"
  Click-On 'Commit'; Check 'commit tab' { Has 'a.txt' }; Right-Ref 'a.txt'; "commit tab menu: $(Items)"; Pick 'Stash Changes...'; [void](Until { (Get-Popup 'Stash Changes') -ne $z }); [T]::Type((Get-Popup 'Stash Changes'), 'second'); Start-Sleep -Milliseconds 300; Off-Option; Dialog 'Stash Changes' '' 'Stash'; Check 'only tracked' { (L) -eq 'On main: second|On main: my work' }; "disk: $(G status --porcelain -uall)"
  Start-Sleep -Milliseconds 600; Click-On 'Stash'; Press 'Stash Changes...'; [void](Until { (Get-Popup 'Stash Changes') -ne $z }); Off-Option; Dialog 'Stash Changes' '' 'Stash'; Dialog 'Nothing to stash' '' 'Close'; "said: $said"; "list: $(L)"
  Check 'two rows' { (Has 'second') -and (Has 'my work') }; Right-Ref 'second'; [void](Until { (Get-Popup 'Menu') -ne $z }); W a.txt "1`nthird`n3`n"; G stash push -q -m third; "in list: $(L)"; Pick 'Drop...'; Dialog 'Drop the stash second?' '' 'Cancel'; "after cancel: $(L)"
  Check 'three rows' { Has 'third' }; Right-Ref 'second'; Pick 'Drop...'; Dialog 'Drop the stash second?' '' 'Drop'; "said: $said"; Check 'right one is gone' { (L) -eq 'On main: third|On main: my work' }
  Remove-Item "$R\src\new.txt"; W a.txt "1`nother`n3`n"; G commit -qam other; Send-Key $h 0x74; Start-Sleep 1
  Right-Ref 'my work'; Pick 'Apply'; Dialog 'The stash has conflicts' '' 'Close'; "said: $said"; Check 'commit tab is open' { Has 'Conflicts' }; "new: $(D src/new.txt), list: $(L)"
  Click-On 'Stash'; Check 'button off in a conflict' { -not (On 'Stash Changes...') }; Right-Ref 'third'; Shot 'off' (Get-Popup 'Menu'); Pick 'Drop...'; Start-Sleep -Milliseconds 500; Check 'drop is off' { (Get-Popup 'Menu') -ne $z -and (Get-Popup 'Drop the stash third?') -eq $z }; Send-Key (Get-Popup 'Menu') 0x1B
  Click-On 'Commit'; Click-On 'a.txt'; Check 'panes' { Find 'Accept Theirs' }; Press 'Accept Theirs'; Dialog 'Replace the file?' '' 'Replace'; Check 'solved' { -not (Has 'Conflicts') }; "a: $(D a.txt)"
  Set-Value 'Commit message' 'solved'; Press-Last 'Commit'; Check 'committed' { (G log -1 --format=%s) -eq 'solved' }; "HEAD: $(G show HEAD:a.txt), left: $(G status --porcelain -uall)"
  "dialogs left: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
