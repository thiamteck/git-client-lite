param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$T = "$Out\r$(Get-Random)"; foreach ($n in 'one', 'two') { git init -q -b main "$T\$n" }
function Recent { (Get-Content "$env:APPDATA\git-client-lite\state.txt" -Encoding UTF8 | ? { $_ -like 'recent=*' } | % { $_ -replace '.*[\\/]' }) -join ',' }
try {
  Start-Lite "$T\one"; $first = $p; $h1 = $h; Start-Lite "$T\two"; $second = $p; "both open: $(Recent)"
  Close-Window; [void]$second.WaitForExit(4000); Close-Window $h1; [void]$first.WaitForExit(4000)
  Check 'both are closed' { $first.HasExited -and $second.HasExited } 500; "recent: $(Recent)"; Check 'list has both' { (Recent) -eq 'two,one' } 500
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { foreach ($q in $first, $second) { if ($q -and -not $q.HasExited) { Stop-Process -Id $q.Id -Force } }; Finish }
