param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; New-Sample repo.sh $R
function M($m, $a = 0, $l = 0) { [S]::SendMessage($b[0], $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
function Point($name) { $r = (Find $name).Current.BoundingRectangle; $c = [U]::ToClient($h, [int]($r.X + 40), [int]($r.Y + $r.Height / 2)); [IntPtr](($c[1] -shl 16) -bor ($c[0] -band 0xffff)) }
function Post($m, $w, $l) { [void][S]::PostMessage($h, $m, [IntPtr]$w, $l) }
try {
  Start-Lite $R; Check 'log is there' { Has 'Change line five' }
  foreach ($entry in 'Annotate', 'Show File at This Commit') {
    Click-On 'Change line five'; Check 'details' { Has 'second.txt' }; $next = Point 'Fix login [web]'; $file = Point 'second.txt'
    Post 0x200 0 $next; Post 0x201 1 $next; Post 0x202 0 $next; Post 0x200 0 $file; Post 0x204 2 $file; Post 0x205 0 $file
    Check 'new details behind the open menu' { (Get-Popup 'Menu') -ne $z -and (Has 'other.txt') }; Pick $entry; Start-Sleep 1; Panes
    Check "6 $entry opens the file of the menu" { (M 2154) -eq 62 -and (Find 'Annotate') } 1000; Shot "a-$($entry.Length)"
    Click-On 'third.txt'; Start-Sleep 1; Click-On 'new.txt'; Start-Sleep 1
  }
  Type-Field 'Search text or hash' 'zzz'; Check 'notice' { (Texts2) -contains 'No commits match.' }
  Add-Content "$R\.git\packed-refs" 'garbage' -Encoding ascii; [T]::Type($h, 'z'); Check 'error' { ((Texts2) -join ' ') -match 'packed-refs' }; Shot 'b'
  Check '8 only the error' { -not ((Texts2) -contains 'No commits match.') } 500
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
