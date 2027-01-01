param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; $ErrorActionPreference = 'Continue'
function W($f, $t) { [IO.File]::WriteAllText("$R\$f", $t) }
git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; G config core.autocrlf false
W a.txt "1`n2`n3`n"; W b.txt "b`n"; G add .; G commit -qm base; G switch -qc side; W a.txt "1`nside`n3`n"; G commit -qam 'Side change' --author 'Ann <ann@example.invalid>'; G switch -q main; W a.txt "1`nmain`n3`n"; G commit -qam 'Main change'; W b.txt "open work`n"
function Banner { ((Texts2) | ? { $_ -match 'in progress|have conflicts' }) -join ' ' }
function Boxes { ((Get-Root).FindAll($Scope::Descendants, (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::CheckBox))) | % { "$($_.Current.Name -replace 'Include ')=$($_.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState)" }) -join ', ' }
function Yes($title, $button) { Check "dialog $title" { (Get-Popup $title) -ne $z }; $d = Get-Popup $title; if ($d -ne $z) { ((Texts (Get-Root $d)) -join ' ') -replace '\s+', ' '; Press $button (Get-Root $d) } }
function Texts($e) { $e.FindAll($Scope::Descendants, [Windows.Automation.Condition]::TrueCondition) | % { $v = $null; if ($_.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$v)) { $v.Current.Value } } }
try {
  G cherry-pick side; Start-Lite $R; Check 'conflict' { Has 'Conflicts' }; "banner: $(Banner)"; "boxes: $(Boxes)"; "message: [$(Get-Value 'Commit message')]"
  Click-On 'a.txt'; Check 'panes' { Find 'Apply' }; Shot 'pick'; Press 'Accept Theirs'; Check 'solved' { (Banner) -match 'only its files' }; "dialogs: $(([U]::Windows($p.Id)).Count)"; "boxes: $(Boxes)"
  Press-Last 'Commit'; Check 'committed' { (G log -1 '--format=%an %s') -eq 'Ann Side change' }; "left: $(G status --porcelain), a: $(G show HEAD:a.txt)"; Check 'banner is gone' { -not (Banner) }; "message: [$(Get-Value 'Commit message')]"
  G revert --no-edit HEAD~1; Send-Key $h 0x74; Check 'revert' { (Banner) -match 'A revert' }; "message: [$(Get-Value 'Commit message')]"; "op: $(G status | Select-Object -First 3)"
  Press 'Abort Revert...'; Yes 'Abort the revert?' 'Abort Revert'; Check 'aborted' { -not (Banner) }; "left: $(G status --porcelain), b: $([IO.File]::ReadAllText("$R\b.txt").Trim())"
  W a.txt "1`nstashed`n3`n"; G stash push -q -- a.txt; W a.txt "1`nnext`n3`n"; G commit -qm next -- a.txt; G stash apply; Send-Key $h 0x74; Check 'stash conflict' { (Banner) -match 'Some files' }; Check 'no abort button' { -not ((Texts2) -match '^Abort') }
  Click-On 'a.txt'; Check 'panes' { Find 'Accept Yours' }; Press 'Accept Yours'; Yes 'Replace the file?' 'Cancel'; "still open: $(G ls-files -u | % { $_.Length -gt 0 })"; Press 'Accept Theirs'; Yes 'Replace the file?' 'Replace'; Check 'stash solved' { -not (Banner) }; "a: $([IO.File]::ReadAllText("$R\a.txt") -replace "`n", '|'), $(G status --porcelain)"
  G checkout -q HEAD -- a.txt; G cherry-pick side side~1; Send-Key $h 0x74; Start-Sleep 1; "sequence: $(Banner)"; Check 'no abort button' { -not ((Texts2) -match '^Abort') }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
