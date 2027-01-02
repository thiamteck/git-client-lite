# Helpers for the window tests. A test dot-sources this file, and has the variables $Exe and $Out.
$S0 = $PSScriptRoot; $z = [IntPtr]::Zero; $script:bad = 0
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Drawing; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class S {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  public static void Click(IntPtr h, int x, int y) { IntPtr l = (IntPtr)((y << 16) | x); PostMessage(h, 0x200, IntPtr.Zero, l); PostMessage(h, 0x201, (IntPtr)1, l); PostMessage(h, 0x202, IntPtr.Zero, l); }
  public static void Shot(IntPtr h, string path) {
    RECT r; GetWindowRect(h, out r);
    using (var b = new Bitmap(r.R - r.L, r.B - r.T)) { using (var g = Graphics.FromImage(b)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); } b.Save(path); }
  }
}
public static class U {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  delegate bool CB(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool ScreenToClient(IntPtr h, ref POINT p);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern bool EnumWindows(CB c, IntPtr l);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] public static extern bool IsWindowEnabled(IntPtr h);
  public static int[] ToClient(IntPtr h, int x, int y) { POINT p; p.X = x; p.Y = y; ScreenToClient(h, ref p); return new[] { p.X, p.Y }; }
  public static List<string> Windows(int pid) { var l = new List<string>(); EnumWindows((h, _) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(300); GetWindowText(h, s, 300); l.Add(h.ToInt64() + "|" + s); } return true; }, IntPtr.Zero); return l; }
}
public static class T {
  [DllImport("user32")] static extern short VkKeyScan(char c);
  [DllImport("user32")] static extern uint MapVirtualKey(uint c, uint t);
  public static void Key(IntPtr h, int vk) { long l = 1 | ((long)MapVirtualKey((uint)vk, 0) << 16); S.PostMessage(h, 0x100, (IntPtr)vk, (IntPtr)l); S.PostMessage(h, 0x101, (IntPtr)vk, (IntPtr)(int)(l | 0xC0000000L)); }
  public static void Type(IntPtr h, string s) { foreach (char c in s) { Key(h, VkKeyScan(c) & 0xff); Thread.Sleep(15); } }
}
// Input with a held key: 0x11 is Ctrl, 0x10 is Shift, and 0 is no key.
public static class K {
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("kernel32")] static extern uint GetCurrentThreadId();
  [DllImport("user32")] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("user32")] static extern bool GetKeyboardState(byte[] s);
  [DllImport("user32")] static extern bool SetKeyboardState(byte[] s);
  static void Held(IntPtr h, int mod, Action send) {
    uint a = GetCurrentThreadId(), b = GetWindowThreadProcessId(h, IntPtr.Zero); AttachThreadInput(a, b, true);
    var s = new byte[256]; GetKeyboardState(s); var o = (byte[])s.Clone();
    if (mod != 0) { s[mod] = 0x80; s[mod == 0x11 ? 0xA2 : 0xA0] = 0x80; SetKeyboardState(s); }
    send(); Thread.Sleep(300); SetKeyboardState(o); AttachThreadInput(a, b, false);
  }
  public static void Chord(IntPtr h, int mod, int key) { Held(h, mod, () => S.PostMessage(h, 0x100, (IntPtr)key, (IntPtr)1)); }
  public static void Click(IntPtr h, int mod, IntPtr at) { Held(h, mod, () => { foreach (uint m in new uint[] { 0x200, 0x201, 0x202 }) { S.PostMessage(h, m, (IntPtr)(m == 0x201 ? 1 : 0), at); Thread.Sleep(80); } }); }
}
'@
[void][S]::SetProcessDPIAware()
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [Windows.Automation.AutomationElement]; $Scope = [Windows.Automation.TreeScope]; $Types = [Windows.Automation.ControlType]

# The settings of the user must not change a result, and a test must not change the settings of the user.
$env:APPDATA = "$Out\appdata"; $env:GIT_CONFIG_GLOBAL = "$Out\gitconfig"
New-Item -ItemType Directory -Force "$env:APPDATA\git-client-lite" | Out-Null
[IO.File]::WriteAllText($env:GIT_CONFIG_GLOBAL, "[user]`n`tname = T`n`temail = t@example.invalid`n[init]`n`tdefaultBranch = main`n[core]`n`tautocrlf = false`n")
# A `git status` of a test must not lock the index while the app runs a rebase. The app sets this for its own commands.
$env:GIT_OPTIONAL_LOCKS = '0'

# No test uses the real Claude Code.
$env:PATH = ($env:PATH.Split(';') | ? { $_ -and -not (Test-Path "$_\claude.exe") -and -not (Test-Path "$_\claude.cmd") }) -join ';'
$Claude = "$Out\claude"
# Puts a program in PATH that waits, and then gives this answer. It stores its input and the files that it sees.
function New-Claude($text, $seconds = 0, $is_error = 'false') {
  New-Item -ItemType Directory -Force $Claude | Out-Null; Remove-Item "$Claude\runs", "$Claude\input", "$Claude\names" -ErrorAction SilentlyContinue
  [IO.File]::WriteAllText("$Claude\answer", "{`"is_error`":$is_error,`"safety_stops`":0,`"result`":`"$text`"}")
  $wait = if ($seconds) { "%SystemRoot%\System32\ping.exe -n $($seconds + 1) 127.0.0.1 >nul`r`n" }
  [IO.File]::WriteAllText("$Claude\claude.cmd", "@echo off`r`necho x>> `"%~dp0runs`"`r`ndir /b > `"%~dp0names`"`r`n%SystemRoot%\System32\findstr.exe `"^`" > `"%~dp0input`"`r`n${wait}type `"%~dp0answer`"`r`n")
  if (-not $env:PATH.StartsWith("$Claude;")) { $env:PATH = "$Claude;$env:PATH" }
}

# The repository of a test is $R.
function G { $ErrorActionPreference = 'SilentlyContinue'; (git -C $R @args 2>$null) -join '|' }
function New-Sample($script, $folder) { & (Join-Path (git --exec-path) '..\..\..\bin\bash.exe') "$S0\$script" $folder.Replace('\', '/') }
function Set-Size($width, $height, $log = 200) { "width=$width`nheight=$height`nlog_height=$log`n" | Out-File "$env:APPDATA\git-client-lite\state.txt" -Encoding ascii }
Set-Size 1150 580

# Results. A test fails if $bad is not 0.
function Fail($what) { $script:bad++; Write-Host "FAIL $what" }
function Until([scriptblock]$test, $ms = 8000) { $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt $ms) { if (& $test) { return $w.ElapsedMilliseconds }; Start-Sleep -Milliseconds 60 }; return -1 }
function Check($what, [scriptblock]$test, $ms = 8000) { $t = Until $test $ms; if ($t -lt 0) { Fail $what } else { "ok   $what ($t ms)" } }
function Stop-Lite { if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force; $p.WaitForExit() } }
function Finish { $p.Refresh(); "alive: $(-not $p.HasExited)"; "failed: $script:bad"; Stop-Lite }

# Windows. $p is the process of the app, and $h is its main window.
function Start-Lite($folder) {
  $script:p = Start-Process $Exe -ArgumentList "`"$folder`"" -PassThru
  $n = 0; do { Start-Sleep -Milliseconds 50; $w = [U]::Windows($p.Id) | ? { $_ -like '*Git Client Lite' } | Select-Object -First 1; $script:h = if ($w) { [IntPtr][long]$w.Split('|')[0] } else { $z }; $n++ } while ($h -eq $z -and $n -lt 200)
  if ($h -eq $z) { throw 'no window' }
  [void][S]::SetWindowPos($h, $z, 20, 10, 0, 0, 0x11); Start-Sleep -Milliseconds 1500
}
function Close-Window($handle = $h) { [void][S]::PostMessage($handle, 0x10, $z, $z) }
function Titles { ([U]::Windows($p.Id) | % { $_.Split('|')[1] } | ? { $_ }) -join ' / ' }
function Get-Popup($title) { $w = [U]::Windows($p.Id) | ? { $_.Split('|')[1] -eq $title } | Select-Object -First 1; if ($w) { [IntPtr][long]$w.Split('|')[0] } else { $z } }
function Wait-Popup($title) { [void](Until { (Get-Popup $title) -ne $z }); $d = Get-Popup $title; if ($d -eq $z) { Fail "no dialog $title, open: $(Titles)" }; $d }
function Shot($name, $handle = $h) { [S]::Shot($handle, "$Out\$name.png") }

# Elements
function Get-Root($handle = $h) { $A::FromHandle($handle) }
function Is($property, $value) { New-Object Windows.Automation.PropertyCondition($property, $value) }
function All($condition = [Windows.Automation.Condition]::TrueCondition, $root = (Get-Root)) { $root.FindAll($Scope::Descendants, $condition) }
function Find($name, $root = (Get-Root)) { $root.FindFirst($Scope::Descendants, (Is $A::NameProperty $name)) }
function Row($name) { All (New-Object Windows.Automation.AndCondition((Is $A::NameProperty $name), (Is $A::ControlTypeProperty $Types::ListItem))) | Select-Object -First 1 }
function Rows { @(All (Is $A::ControlTypeProperty $Types::ListItem) | % { $_.Current.Name }) }
function Has($text) { (Rows) -contains $text }
function Texts2($root = (Get-Root)) { All -root $root | % { $_.Current.Name } | ? { $_ } | Select-Object -Unique }
function Texts($handle) { All -root (Get-Root $handle) | % { $v = $null; if ($_.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$v)) { $v.Current.Value } } }
function Get-Value($name, $root = (Get-Root)) { (Find $name $root).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value }
function Set-Value($name, $text, $root = (Get-Root)) { (Find $name $root).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 300 }
function Items { [void](Until { (Get-Popup 'Menu') -ne $z }); (Texts2 (Get-Root (Get-Popup 'Menu'))) -join ',' }

# Input
function Press($name, $root = (Get-Root)) { $e = Find $name $root; if (-not $e) { Fail "not found: $name"; return }; $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 500 }
# Presses the last button with this name. "Commit" is also the name of a tab.
function Press-Last($name, $wait = 1800) { $e = All (Is $A::NameProperty $name) | ? { $_.Current.ControlType -eq $Types::Button } | Select-Object -Last 1; $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds $wait }
function Toggle($name) { (Find $name).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep -Milliseconds 700 }
function Point-Of($e, $dx, $handle = $h) { $r = $e.Current.BoundingRectangle; $c = [U]::ToClient($handle, [int]($r.X + [Math]::Min($r.Width / 2, $dx)), [int]($r.Y + $r.Height / 2)); [IntPtr](($c[1] -shl 16) -bor ($c[0] -band 0xffff)) }
function Send-Click($e, $dx, [switch]$Right, $handle = $h) { $l = Point-Of $e $dx $handle; $m = if ($Right) { 0x204, 0x205 } else { 0x201, 0x202 }; [void][S]::PostMessage($handle, 0x200, $z, $l); [void][S]::PostMessage($handle, $m[0], [IntPtr]1, $l); [void][S]::PostMessage($handle, $m[1], $z, $l); Start-Sleep -Milliseconds 600 }
# Presses the left button on a row, and moves the mouse. Without -Hold, it also releases the button.
function Send-Drag($from, $to, $dy = 0, [switch]$Hold) {
  $a = (Point-Of $from 160).ToInt64(); $b = (Point-Of $to 160).ToInt64(); $y1 = $a -shr 16; $y2 = ($b -shr 16) + $dy; $x = $a -band 0xffff
  $at = { param($y) [IntPtr][long](([int]$y -shl 16) -bor $x) }
  [void][S]::PostMessage($h, 0x200, $z, (& $at $y1)); [void][S]::PostMessage($h, 0x201, [IntPtr]1, (& $at $y1)); Start-Sleep -Milliseconds 200
  1..8 | % { [void][S]::PostMessage($h, 0x200, [IntPtr]1, (& $at ($y1 + ($y2 - $y1) * $_ / 8))); Start-Sleep -Milliseconds 30 }
  $script:dropAt = & $at $y2; if (-not $Hold) { Drop-It }
}
function Drop-It { [void][S]::PostMessage($h, 0x202, $z, $dropAt); Start-Sleep -Milliseconds 600 }
function Click-On($name, [switch]$Right, $Dx = 160, $root = (Get-Root), $handle = $h) { $e = Find $name $root; if (-not $e) { Fail "not found: $name"; return }; Send-Click $e $Dx -Right:$Right -handle $handle }
function Right-Ref($name) { $e = Row $name; if (-not $e) { Fail "no row $name"; return }; Send-Click $e 60 -Right }
function Mod-Click($name, $mod = 0) { $e = Row $name; if (-not $e) { Fail "no row $name"; return }; [K]::Click($h, $mod, (Point-Of $e 60)); Start-Sleep -Milliseconds 400 }
function Send-Text($handle, $text) { foreach ($c in $text.ToCharArray()) { [void][S]::PostMessage($handle, 0x102, [IntPtr][int]$c, [IntPtr]1) }; Start-Sleep -Milliseconds 300 }
function Send-Key($handle, $vk) { [T]::Key($handle, $vk); Start-Sleep -Milliseconds 300 }
function Type-Field($field, $text) { Click-On $field; [T]::Type($h, $text.ToLower()) }
# Windows refuses Invoke for an entry that is off, so click it with the mouse.
function Pick($entry) { $m = Wait-Popup 'Menu'; if ($m -eq $z) { return }; $e = Find $entry (Get-Root $m); if ($e -and -not $e.Current.IsEnabled) { Send-Click $e 20 -handle $m } else { Press $entry (Get-Root $m) } }
# Keeps the text of the dialog in $said.
function Dialog($title, $text, $button) { $d = Wait-Popup $title; if ($d -eq $z) { return }; if ($text) { [T]::Type($d, $text); Start-Sleep -Milliseconds 300 }; $script:said = (Texts2 (Get-Root $d)) + (Texts $d) -join ' '; if ($button) { Press $button (Get-Root $d) } }

# Enters a file in the dialog of Windows, and keeps the suggested name in $suggested. UI Automation has no actions for these controls.
function File-Dialog($title, $id, $file) {
  $d = Wait-Popup $title; if ($d -eq $z) { return }; $class = { param($name, $id) All (New-Object Windows.Automation.AndCondition((Is $A::ClassNameProperty $name), (Is $A::AutomationIdProperty $id))) (Get-Root $d) | Select-Object -First 1 }
  Check "field of $title" { & $class 'Edit' $id }; $e = & $class 'Edit' $id; $script:suggested = $e.Current.Name; $edit = [IntPtr]$e.Current.NativeWindowHandle
  [void][S]::SendMessage($edit, 0xB1, $z, [IntPtr]-1); Send-Text $edit $file; [void][S]::PostMessage([IntPtr](& $class 'Button' '1').Current.NativeWindowHandle, 0xF5, $z, $z); Check "$title is closed" { (Get-Popup $title) -eq $z }
}

# The clipboard is the one of the user. Another program can use it at the same time, so try again. It does not work while the screen is locked.
function Clip([scriptblock]$do) { Add-Type -AssemblyName System.Windows.Forms; for ($n = 0; ; $n++) { try { return & $do ([Windows.Forms.Clipboard]) } catch { if ($n -ge 5) { throw } } } }
# Runs a block, and puts the old text, files, or picture back.
function Use-Clipboard([scriptblock]$block) {
  $old = Clip { param($c) if ($c::ContainsFileDropList()) { , $c::GetFileDropList() } elseif ($c::ContainsImage()) { $c::GetImage() } elseif ($c::ContainsText()) { $c::GetText() } }
  try { & $block } finally {
    Clip { param($c) if ($old -is [string]) { $c::SetText($old) } elseif ($old -is [Drawing.Image]) { $c::SetImage($old) } elseif ($old) { $c::SetFileDropList($old) } else { $c::Clear() } }
  }
}
function Get-Clip { Clip { param($c) $c::GetText() } }
function Set-Clip($text) { Clip { param($c) $c::SetText($text) } }

# The editor. $b has the panes from left to right.
function Panes { $e = [S]::FindWindowEx($h, $z, 'GitClientLiteEditor', [NullString]::Value); $script:b = @(); $last = $z; 1..3 | % { $last = [S]::FindWindowEx($e, $last, 'Scintilla', [NullString]::Value); $script:b += $last } }
function Sel($w) { '{0}-{1}' -f [S]::SendMessage($w, 2143, $z, $z), [S]::SendMessage($w, 2145, $z, $z) }
function Line($w) { [S]::SendMessage($w, 2166, [S]::SendMessage($w, 2008, $z, $z), $z).ToInt32() }
