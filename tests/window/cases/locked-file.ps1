param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)"; New-Item -ItemType Directory $R | Out-Null
G init -q -b main; G config user.name T; G config user.email t@example.invalid; G config core.autocrlf false; G config commit.gpgsign false
[IO.File]::WriteAllText("$R\a.txt", "1`n2`n3`n4`n5`n"); [IO.File]::WriteAllText("$R\b.txt", "b`n"); G add -A; G commit -q -m base
[IO.File]::WriteAllText("$R\a.txt", "1`nX`n3`nY`n5`n"); [IO.File]::WriteAllText("$R\b.txt", "bb`n")
function M($m, $a = 0, $l = 0) { [S]::SendMessage($b[1], $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Boxes { (0..((M 2154) - 1) | % { $k = M 2046 $_; if ($k -band 16) { "$_+" } elseif ($k -band 32) { "$_-" } }) -join ' ' }
try {
  Start-Lite $R; Check 'list' { Has 'a.txt' }; Click-On 'a.txt'; Start-Sleep 1; Panes
  $x = (M 2243 0) + (M 2243 1) + [int]((M 2243 2) / 2); $y = (M 2279 0) * ((M 2220 1) - (M 2152)) + 6; [S]::Click($b[1], $x, $y)
  Check 'dash' { (Boxes) -eq '1- 3+' }; Click-On 'b.txt'; Start-Sleep 1
  $lock = [IO.File]::Open("$R\a.txt", 'Open', 'ReadWrite', 'None'); [IO.File]::WriteAllText("$R\new.txt", "n`n"); Send-Key $h 0x74
  Check 'the list is new' { Has 'new.txt' }; $lock.Close(); Click-On 'a.txt'; Check 'the choice stays' { (Boxes) -eq '1- 3+' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
