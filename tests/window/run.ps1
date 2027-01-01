# Runs the window tests. Each test has its own invisible desktop, so nothing appears on the screen.
# Usage: run.ps1 [-Exe <program>] [name of a test]...
param([string]$Exe, [int]$Jobs = 3, [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Names)
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$env:USERPROFILE\.cargo-target\git-client-lite" }
if (-not $Exe) { $Exe = "$target\release\git-client-lite.exe" }
if (-not (Test-Path $Exe)) { "$Exe does not exist. Run: mise exec -- cargo build --release"; exit 1 }
$Exe = (Resolve-Path $Exe).Path
if (-not $Names) { $Names = Get-ChildItem "$PSScriptRoot\cases\*.ps1" | % { $_.BaseName } }
$unknown = $Names | ? { -not (Test-Path "$PSScriptRoot\cases\$_.ps1") }; if ($unknown) { "No such test: $($unknown -join ', ')"; exit 1 }
Add-Type @'
using System; using System.Runtime.InteropServices;
public class Desk {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SI { public int cb; public string r, desktop, title; public int x, y, w, h, cx, cy, fill, flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr p, t; public int pid, tid; }
  [DllImport("user32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateDesktop(string n, IntPtr d, IntPtr m, int f, uint a, IntPtr s);
  [DllImport("user32")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcess(string a, System.Text.StringBuilder c, IntPtr p, IntPtr t, bool i, uint f, IntPtr e, string d, ref SI s, out PI o);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  IntPtr desktop; public int Pid;
  public Desk(string name, string cmd) {
    desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero); if (desktop == IntPtr.Zero) throw new Exception("no desktop: " + Marshal.GetLastWin32Error());
    var s = new SI(); s.cb = Marshal.SizeOf(s); s.desktop = "winsta0\\" + name; PI o;
    if (!CreateProcess(null, new System.Text.StringBuilder(cmd), IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, null, ref s, out o)) throw new Exception("no process: " + Marshal.GetLastWin32Error());
    Pid = o.pid; CloseHandle(o.p); CloseHandle(o.t);
  }
  public void Close() { CloseDesktop(desktop); }
}
'@
$root = "$env:TEMP\git-client-lite-window\$(Get-Date -Format yyyyMMdd-HHmmss)-$PID"; "Output: $root"
$left = [Collections.Queue]$Names; $running = @(); $failed = @()
while ($left.Count -or $running) {
  while ($left.Count -and $running.Count -lt $Jobs) {
    $name = $left.Dequeue(); $out = "$root\$name"; [void](New-Item -ItemType Directory $out)
    $script = "& '$PSScriptRoot\cases\$name.ps1' -Exe '$Exe' -Out '$out' *> '$out\log.txt'"
    $code = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($script))
    $desk = New-Object Desk "window-test-$PID-$name", "powershell.exe -NoProfile -ExecutionPolicy Bypass -EncodedCommand $code"
    $running += [pscustomobject]@{ Name = $name; Out = $out; Desk = $desk; Process = (Get-Process -Id $desk.Pid -ErrorAction SilentlyContinue); Watch = [Diagnostics.Stopwatch]::StartNew() }
  }
  Start-Sleep -Milliseconds 200
  foreach ($t in $running) {
    $slow = $t.Watch.Elapsed.TotalSeconds -gt 180; $ended = -not $t.Process -or $t.Process.HasExited
    if (-not $ended -and -not $slow) { continue }
    # This also stops the app and its Git commands.
    if (-not $ended) { taskkill.exe /PID $t.Desk.Pid /T /F | Out-Null }
    $t.Desk.Close(); $log = @(Get-Content "$($t.Out)\log.txt" -Encoding Unicode -ErrorAction SilentlyContinue)
    $good = -not $slow -and $log -contains 'failed: 0'
    "{0} {1} ({2:N0} s)" -f $(if ($good) { 'ok  ' } else { 'FAIL' }), $t.Name, $t.Watch.Elapsed.TotalSeconds
    if (-not $good) { $failed += $t.Name; if ($slow) { '     stopped after 180 seconds' }; $log | ? { $_ -match '^FAIL|Exception' } | % { "     $_" } }
    $t.Watch.Stop(); $t.Out = $null
  }
  $running = @($running | ? { $_.Out })
}
"$($Names.Count) tests, $($failed.Count) failed"
if ($failed) { exit 1 }
