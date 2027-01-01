param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$R = "$Out\repo-$(Get-Random)"; $ErrorActionPreference = 'Continue'
git init -q -b main $R; G config user.name Me; G config user.email me@example.invalid; G config core.autocrlf false
[IO.File]::WriteAllText("$R\a.txt", "1`n"); G add .; G commit -qm base
$script:n = 0
function Step($t, [scriptblock]$do) { Click-On 'base'; & $do; $script:n++; $b = "b$n"; git -C $R branch $b; Send-Key $h 0x74; Check "F5 works after: $t" { Has $b } }
try { "width=1150`nheight=700`nlog_height=400`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii
 Start-Lite $R; [void](Until { Has 'base' })
 Step 'nothing' { }; Step 'UIA Files' { Press 'Files' }; Step 'UIA Commit' { Press 'Commit' }
 Step 'mouse Files' { Click-On 'Files' }; Step 'mouse Commit' { Click-On 'Commit' }; Step 'mouse Tree' { Click-On 'Folder Tree' }; Step 'UIA Tree' { Press 'Folder Tree' }
} catch { $script:bad++; "FAIL $_" } finally { Finish }
