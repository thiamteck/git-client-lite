param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
git init -q --bare "$R.git"; git -C $R remote add origin "$R.git"; git -C $R push -q -u origin main
# Clicks the last element with this name, because a branch label in the log can have the same one.
function Right-Ref($name) { $e = (Get-Root).FindAll($Scope::Descendants, (New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name)), (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem))))) | Select-Object -First 1; if (-not $e) { "NO ROW $name"; return }; $r = $e.Current.BoundingRectangle; $c = [U]::ToClient($h, [int]($r.X + 60), [int]($r.Y + $r.Height / 2)); $l = [IntPtr](($c[1] -shl 16) -bor ($c[0] -band 0xffff)); foreach ($m in 0x200, 0x204, 0x205) { [void][S]::PostMessage($h, $m, $z, $l) }; Start-Sleep -Milliseconds 500 }
try { "width=1150`nheight=580`nlog_height=310`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
  git -C $R checkout -q src; Start-Lite $R; Check "log" { Has 'Change line five' }
  Right-Ref 'Change line five'; "commit menu: $(Items)"; Shot 'menu' (Get-Popup 'Menu'); Pick 'New Branch...'; Dialog 'New Branch' 'old' 'Create'; "said: $said"; Check 'branch at the commit' { (G log -1 --format=%s old) -eq 'Change line five' -and (G branch --show-current) -eq 'old' }
  Check 'old in list' { Has 'old' }; Right-Ref 'old'; "current branch: $(Items)"; Pick 'Rename...'; Dialog 'Rename Branch' 'main' 'Rename'; Check 'error stays in the dialog' { (Get-Popup 'Rename Branch') -ne $z -and ((Texts (Get-Popup 'Rename Branch')) -join ' ') -match 'already exists' }; Shot 'error' (Get-Popup 'Rename Branch')
  Dialog 'Rename Branch' 'older' 'Rename'; Check 'renamed' { (G branch --show-current) -eq 'older' }
  Check 'new name' { Has 'older' }; Right-Ref 'main'; Pick 'Switch'; Check 'switched' { (G branch --show-current) -eq 'main' }; Start-Sleep 1
  Right-Ref 'older'; Pick 'Delete...'; Check 'deleted without a question' { -not (G branch --list older) }; "open changes stay: $(G status --porcelain)"
  git -C $R branch x feature~1; git -C $R branch f2 feature; git -C $R update-ref refs/heads/f2 (git -C $R commit-tree -p feature -m own 'feature^{tree}'); Send-Key $h 0x74; Check 'f2' { Has 'f2' }
  Click-On 'f2'; Check 'log of f2' { Has 'own' }; Right-Ref 'f2'; Pick 'Delete...'; Dialog 'Delete f2?' '' 'Cancel'; "said: $said"; "kept: $(G branch --list f2)"
  Right-Ref 'f2'; Pick 'Rename...'; Dialog 'Rename Branch' 'f3' 'Rename'; "said: $said"; Check 'log follows the rename' { (Has 'own') -and (Has 'f3') -and -not (Has 'Merge the feature') }
  Right-Ref 'f3'; Pick 'Delete...'; Dialog 'Delete f3?' '' 'Delete Anyway'; Check 'log back to all' { -not (G branch --list f3) -and (Has 'Merge the feature') }
  Right-Ref 'Rename to second'; Pick 'New Tag...'; Dialog 'New Tag' 'v1' 'Create'; "said: $said"; Check 'tag' { (G log -1 --format=%s refs/tags/v1) -eq 'Rename to second' -and (Has 'v1') -and (Has 'Tags') }
  Click-On 'v1'; Check 'log of the tag' { (Has 'Rename to second') -and -not (Has 'Rename to third') }; Shot 'tag'
  Right-Ref 'v1'; "tag menu: $(Items)"; Pick 'Push Tag...'; Dialog 'Push the tag v1?' '' 'Push'; "said: $said"; Check 'pushed' { (git -C "$R.git" tag) -eq 'v1' }; Start-Sleep 1
  Right-Ref 'v1'; Pick 'Delete Tag...'; Dialog 'Delete the tag v1?' '' 'Delete'; Check 'tag is gone' { -not (G tag) -and -not (Has 'Tags') }; "remote keeps it: $(git -C "$R.git" tag)"
  "dialogs left: $(([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ')"
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
