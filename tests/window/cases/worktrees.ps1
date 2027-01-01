param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$T = "$Out\r$(Get-Random)"; New-Item -ItemType Directory $T | Out-Null; $R = "$T\bookshop"; New-Sample repo.sh $R
git -C $R branch topic/discount main; [IO.File]::WriteAllText("$R\.git\info\exclude", "*.env`n")
# The other windows of the app that this test opened
function Children { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | ? { $_.ExecutablePath -eq $Exe }) }
function Close-Children { Children | % { Stop-Process -Id $_.ProcessId -Force }; [void](Until { @(Children).Count -eq 0 }) }
function Wait-Child($name) { [void](Until { (Children | % { [U]::Windows($_.ProcessId) }) -like "*$name*Git Client Lite" } 15000); (Children | % { [U]::Windows($_.ProcessId) }) -join ' / ' }
# The label beside a field has the same name.
function Field($name, $root) { $root.FindFirst($Scope::Descendants, (New-Object Windows.Automation.AndCondition((Is $A::NameProperty $name), (Is $A::ControlTypeProperty $Types::Edit)))).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern) }
function Get-Value($name, $root) { (Field $name $root).Current.Value }
function Set-Value($name, $text, $root) { (Field $name $root).SetValue($text); Start-Sleep -Milliseconds 300 }
function Is-On($name, $d) { (Find $name (Get-Root $d)).Current.IsEnabled }
function Marks($d) { All (Is $A::ControlTypeProperty $Types::ListItem) (Get-Root $d) | % { $_.Current.Name } }
function Select-Row($d, $name) { Click-On $name -root (Get-Root $d) -handle $d -Dx 60; Start-Sleep -Milliseconds 300 }
$Tree = "$T\bookshop-topic-discount"
try { Set-Size 1150 620 310
  Start-Lite $R; Check 'log' { Has 'topic/discount' }
  Right-Ref 'topic/discount'; "branch menu: $(Items)"; Pick 'New Worktree...'; $d = Wait-Popup 'New Worktree'; Shot 'new' $d
  $f = Get-Root $d; "fields: $((Texts $d) -join ' | ')"; if ((Get-Value 'New branch' $f) -or (Get-Value 'New folder' $f) -ne 'bookshop-topic-discount') { Fail 'start values' }
  Set-Value 'New folder' '..' $f; Press 'Create and Open' $f; Dialog 'New Worktree failed' $null 'Close'; "said: $($said -replace '\s+', ' ')"
  $d = Wait-Popup 'New Worktree'; $f = Get-Root $d; if ((Get-Value 'New folder' $f) -ne '..') { Fail 'the values stay after an error' }; Set-Value 'New folder' 'bookshop-topic-discount' $f
  Press 'Create and Open' $f; Check 'worktree' { (git -C $Tree branch --show-current 2>$null) -eq 'topic/discount' }; $c = Wait-Child 'bookshop-topic-discount'; "second window: $c"; if (@(Children).Count -ne 1 -or $c -notlike '*bookshop-topic-discount*') { Fail 'second window' }
  if ((G branch --show-current) -ne 'main' -or (Titles) -notlike '*bookshop*') { Fail 'the first window changed' }

  Right-Ref 'main'; Pick 'New Worktree...'; $d = Wait-Popup 'New Worktree'; $f = Get-Root $d; if ((Get-Value 'New branch' $f) -ne 'main-2' -or (Get-Value 'New folder' $f) -ne 'bookshop-main-2') { Fail 'free name' }
  Set-Value 'New branch' '' $f; if (Is-On 'Create and Open' $d) { Fail 'a used branch needs a new one' }; Send-Key $d 0x1B; Check 'closed' { (Get-Popup 'New Worktree') -eq $z }
  if ((G branch --list main-2) -or (Test-Path "$T\bookshop-main-2")) { Fail 'Escape created something' }

  Press 'Branch'; Shot 'branches' (Get-Popup 'Menu'); Pick 'topic/discount'; Dialog 'topic/discount is open in another worktree' $null 'Cancel'; "said: $($said -replace '\s+', ' ')"; if ($said -notmatch 'bookshop-topic-discount') { Fail 'path in the question' }; if ((G branch --show-current) -ne 'main') { Fail 'switched' }
  Right-Ref 'topic/discount'; $m = Items; "used branch: $m"; if ($m -notmatch 'Open Worktree' -or $m -match '(^|,)Switch(,|$)') { Fail 'menu of a used branch' }
  Close-Children; Pick 'Open Worktree'; "opened again: $(Wait-Child 'bookshop-topic-discount')"; Check 'open again' { @(Children).Count -eq 1 }

  Press 'Repository'; Pick 'Worktrees...'; $d = Wait-Popup 'Worktrees'; Shot 'list' $d; $l = (Marks $d) -join ' | '; "list: $l"; if ($l -ne 'bookshop, main, main, current | bookshop-topic-discount, topic/discount') { Fail 'list' }
  if ((Is-On 'Open' $d) -or (Is-On 'Delete...' $d)) { Fail 'the current worktree has no action' }; Close-Children
  [IO.File]::WriteAllText("$Tree\note.txt", 'mine'); Select-Row $d 'bookshop-topic-discount, topic/discount'; Press 'Delete...' (Get-Root $d); Dialog 'The worktree stays' $null 'Close'; "said: $($said -replace '\s+', ' ')"; if ($said -notmatch 'note.txt') { Fail 'names the new file' }; if (-not (Test-Path "$Tree\note.txt")) { Fail 'the file is gone' }
  Rename-Item "$Tree\note.txt" 'my.env'; $d = Wait-Popup 'Worktrees'; Press 'Delete...' (Get-Root $d); $q = Wait-Popup 'Delete this worktree?'; Shot 'question' $q; Dialog 'Delete this worktree?' $null 'Cancel'; "said: $($said -replace '\s+', ' ')"; if ($said -notmatch 'my.env') { Fail 'names the ignored file' }; if (-not (Test-Path "$Tree\my.env")) { Fail 'the ignored file is gone' }
  $d = Wait-Popup 'Worktrees'; Press 'Delete...' (Get-Root $d); Dialog 'Delete this worktree?' $null 'Delete'; Check 'deleted' { -not (Test-Path $Tree) }; $d = Wait-Popup 'Worktrees'; "list: $((Marks $d) -join ' | ')"; Send-Key $d 0x1B
  Check 'the branch stays' { (Has 'topic/discount') -and (G branch --list 'topic/discount') }

  G worktree add -q "$T\gone" feature; Rename-Item "$T\gone" 'moved'; Press 'Repository'; Pick 'Worktrees...'; $d = Wait-Popup 'Worktrees'; "list: $((Marks $d) -join ' | ')"; Select-Row $d 'gone, feature, missing'; Shot 'missing' $d; if (Is-On 'Open' $d) { Fail 'a missing worktree opens' }
  Press 'Delete...' (Get-Root $d); Dialog 'Remove the entry of this worktree?' $null 'Remove'; "said: $($said -replace '\s+', ' ')"; if ($said -notmatch 'drive') { Fail 'explains a drive' }; $d = Wait-Popup 'Worktrees'; Check 'only the entry is gone' { @(Marks $d).Count -eq 1 -and (Test-Path "$T\moved\.git") }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Close-Children; Finish }
