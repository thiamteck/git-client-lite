param($Exe, $Out)
. "$PSScriptRoot\..\lib.ps1"
$ErrorActionPreference = 'Continue'
$R = "$Out\r$(Get-Random)\bookshop"; New-Sample merge-repo.sh $R
$java = "$R\src\shop\Order.java"; $t = [IO.File]::ReadAllText($java)
[IO.File]::WriteAllText($java, $t.Replace("import java.util.List;`n", "import java.util.List;`nimport java.util.Objects;`n").Replace("this.items = items;", "this.items = Objects.requireNonNull(items);").Replace("return items.size();", "return items.stream().mapToInt(Item::copies).sum();").Replace('"Order with " + size() + " items"', '"Order with " + size() + " books"'))
function M($m, $a = 0, $l = 0, $w = $b[1]) { [S]::SendMessage($w, $m, [IntPtr]$a, [IntPtr]$l).ToInt64() }
# The words with the indicator, as text positions of each side.
function Words($w) { $n = M 2006 0 0 $w; $text = ''; for ($i = 0; $i -lt $n; $i++) { if (M 2507 8 $i $w) { $text += [char](M 2007 $i 0 $w) } elseif ($text -and $text[-1] -ne '|') { $text += '|' } }; $text }
try {
  Start-Lite $R; Check 'list' { Has 'Order.java' }; Click-On 'Order.java'; Start-Sleep 1; Panes; Shot 'a-words'
  Check 'left' { (Words $b[0]) -eq 'size|items|' }; Check 'right' { (Words $b[1]) -eq 'Objects.requireNonNull(|)|stream().mapToInt(Item::copies).sum|books|' }
} catch { $script:bad++; "FAIL $_ $($_.ScriptStackTrace)" } finally { Finish }
