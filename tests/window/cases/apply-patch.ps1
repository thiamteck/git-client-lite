param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'; Set-Size 1150 700 120
$R = "$Out\r$(Get-Random)"; git init -q -b main $R
function Put($name, $text) { [IO.File]::WriteAllText("$R\$name", $text) }
function Read-It($name) { [IO.File]::ReadAllText("$R\$name") }
function Patch-For($name, $old, $new) { "diff --git a/$name b/$name`n--- a/$name`n+++ b/$name`n@@ -1,3 +1,3 @@`n 1`n-$old`n+$new`n 3`n" }
function Tab { (All (Is $A::ControlTypeProperty $Types::CheckBox) | ? { $_.Current.Name -like 'Include *' } | % { ($_.Current.Name -replace 'Include ') + $(if ($_.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq 'On') { '+' } else { '-' }) }) -join ' ' }
function Apply($entry) { Press 'Repository'; Pick $entry }
$file = 'Apply Patch...'; $clipboard = 'Apply Patch from Clipboard'
foreach ($name in 'a.txt', 'b.txt', 'c.txt') { Put $name "1`n2`n3`n" }; G add -A; G commit -qm base; Put 'c.txt' "1`nsee`n3`n"
$new = "diff --git a/new.txt b/new.txt`nnew file mode 100644`n--- /dev/null`n+++ b/new.txt`n@@ -0,0 +1 @@`n+new`n"
[IO.File]::WriteAllText("$Out\one.patch", (Patch-For 'a.txt' '2' 'two') + $new); [IO.File]::WriteAllText("$Out\b.patch", (Patch-For 'b.txt' '2' 'two')); [IO.File]::WriteAllText("$Out\bad.patch", (Patch-For 'b.txt' 'two' '2') + (Patch-For 'a.txt' 'x' 'y'))
[IO.File]::WriteAllText("$Out\edit.patch", "diff --git a/b.txt b/b.txt`n--- a/b.txt`n+++ b/b.txt`n@@ -1,3 +1,3 @@`n Q1`n two`n-3`n+three`n")
try {
  Start-Lite $R; Check 'files' { Has 'c.txt' }
  Send-Click (Row 'Changes') 200 -Right; Pick 'New Changelist...'; $d = Wait-Popup 'New Changelist'; (Get-Root $d).FindFirst($Scope::Descendants, (Is $A::ControlTypeProperty $Types::Edit)).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('Fix'); Press 'Create' (Get-Root $d); Check 'Fix' { Has 'Fix' }
  Send-Click (Row 'Fix') 200 -Right; Pick 'Set Active Changelist'; Check 'active' { Has 'Fix (active)' }
  Apply $file; File-Dialog 'Open' '1148' "$Out\one.patch"; Check 'the changes are in the active list' { (Tab) -eq 'Fix (active)+ a.txt+ new.txt+ Changes- c.txt-' }; "$(Tab)"; Check 'content' { (Read-It 'a.txt') -eq "1`ntwo`n3`n" -and (Read-It 'new.txt') -eq "new`n" } 200; Shot 'a-applied'
  Apply $file; File-Dialog 'Open' '1148' "$Out\one.patch"; Dialog 'Apply Patch failed' $null $null; Shot 'b-again' (Get-Popup 'Apply Patch failed'); "said: $said"; Check 'the message names the file' { $said -match 'a\.txt' } 200; Press 'Close' (Get-Root (Get-Popup 'Apply Patch failed')); Check 'nothing changed' { (Read-It 'a.txt') -eq "1`ntwo`n3`n" } 200
  # An edit in another file, that is not saved yet
  Click-On 'c.txt' -Dx 200; Check 'c' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 4 }; Start-Sleep 1; [void][S]::SendMessage($b[1], 2024, $z, $z); Send-Text $b[1] 'Q'
  Apply $file; File-Dialog 'Open' '1148' "$Out\b.patch"; Check 'b is changed' { (Read-It 'b.txt') -eq "1`ntwo`n3`n" }; Check 'the edit is saved' { (Read-It 'c.txt') -eq "Q1`nsee`n3`n" } 200
  # An edit in the same file
  Check 'b' { Has 'b.txt' }; Click-On 'b.txt' -Dx 200; Check 'b is open' { Panes; [S]::SendMessage($b[1], 2154, $z, $z).ToInt32() -eq 4 }; Start-Sleep 1; [void][S]::SendMessage($b[1], 2024, $z, $z); Send-Text $b[1] 'Q'
  Apply $file; File-Dialog 'Open' '1148' "$Out\edit.patch"; Check 'the edit and the patch' { (Read-It 'b.txt') -eq "Q1`ntwo`nthree`n" }; Shot 'c-same'
  Start-Sleep 1; [void][S]::SendMessage($b[1], 2024, $z, $z); Send-Text $b[1] 'Z'; Apply $file; File-Dialog 'Open' '1148' "$Out\bad.patch"; Dialog 'Apply Patch failed' $null 'Close'; Check 'the edit stays' { (Read-It 'b.txt') -eq "ZQ1`ntwo`nthree`n" } 2000
  # Some programs change all line ends of a copied text.
  $again = (Patch-For 'a.txt' 'two' 'again').Replace("`n", "`r`n")
  Use-Clipboard {
    Set-Clip $again; Apply $clipboard; Check 'from the clipboard' { (Read-It 'a.txt') -eq "1`nagain`n3`n" }
    Clip { param($c) $c::Clear() }; Apply $clipboard; Dialog 'No patch' $null 'Close'; Check 'an empty clipboard' { $said -match 'The clipboard has no patch\.' } 200
    Clip { param($c) $c::SetImage((New-Object Drawing.Bitmap 4, 4)) }; Apply $clipboard; Dialog 'No patch' $null 'Close'; Check 'a picture' { $said -match 'The clipboard has no patch\.' } 200
    Set-Clip 'hello'; Apply $clipboard; Dialog 'Apply Patch failed' $null 'Close'; "said: $said"
  }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
