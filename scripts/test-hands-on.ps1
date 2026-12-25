# The checks that need the real keyboard, pointer, foreground, clipboard and full screen. About a minute.
# It takes over the PC while it runs: don't run it while someone is working. It asks before it starts.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\test-hands-on.ps1 [-Exe path\to\drift.exe]
param([string]$Exe = "$PSScriptRoot\..\dist\drift.exe")
$ErrorActionPreference = 'Stop'
"This opens Drift in front, types, moves the pointer, copies one address to the clipboard and goes full screen for a moment.
It tests: opening in front, shortcuts while a page has the keyboard, a held key, focus after switching tabs, Escape on a
loading page, copying an address, F11, a video in full screen, a second launch, dragging the window, and Windows' save and folder dialogs."
if ((Read-Host 'Hands off the keyboard and mouse. Start? (y/n)') -ne 'y') { exit }

Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int n);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint how, UIntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static uint Front() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
  public static string FrontClass() { var s = new StringBuilder(99); GetClassName(GetForegroundWindow(), s, 99); return s.ToString(); }
}
'@
[void][Win]::SetProcessDPIAware()
Add-Type -AssemblyName System.Windows.Forms

$script:failed = 0
function Test-That($name, [scriptblock]$check, $seconds = 6) {
    $end = (Get-Date).AddSeconds($seconds)
    do { $good = [bool](& $check); if (-not $good) { Start-Sleep -Milliseconds 100 } } until ($good -or (Get-Date) -gt $end)
    if (-not $good) { $script:failed++ }
    '{0}  {1}' -f $(if ($good) { 'PASS' } else { 'FAIL' }), $name
}
function Send-Down([byte]$key) { [Win]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
function Send-Up([byte]$key) { [Win]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
# Holds every key given in order, then lets go.
function Send-Keys([byte[]]$keys, $repeats = 1) {
    if ($drift -and [Win]::Front() -ne $drift.Id) { throw 'Drift is not in front, so nothing more is typed.' }
    foreach ($k in $keys) { Send-Down $k }
    for ($i = 1; $i -lt $repeats; $i++) { Start-Sleep -Milliseconds 40; Send-Down $keys[-1] }
    [array]::Reverse($keys); foreach ($k in $keys) { Send-Up $k }
    Start-Sleep -Milliseconds 300
}
function Send-Click($x, $y) { [void][Win]::SetCursorPos($x, $y); [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300 }
function Open-Address($text) { Send-Keys 0x11, 0x4C; [System.Windows.Forms.SendKeys]::SendWait($text + '{ENTER}') }
function Get-Title { $drift.Refresh(); $drift.MainWindowTitle }
function Get-Rect { $r = New-Object Win+RECT; [void][Win]::GetWindowRect($window, [ref]$r); $r }
function Test-Full { $r = Get-Rect; $r.L -eq 0 -and $r.T -eq 0 -and $r.R -eq [Win]::GetSystemMetrics(0) -and $r.B -eq [Win]::GetSystemMetrics(1) }
function Get-TabCount { @(Get-Content "$data\session.txt" | Where-Object { $_ -match '^(tab|active)\t' }).Count }

$ctrl, $shift, $tab, $esc, $f11 = 0x11, 0x10, 0x09, 0x1B, 0x7A
$site = 'http://localhost:8771'
$data = Join-Path $env:TEMP "drift-hands-on-$PID"
New-Item -ItemType Directory "$data\files" | Out-Null
@{ 'keys.escapeStops' = $true; 'downloads.ask' = $true; downloads = "$data\files" } | ConvertTo-Json | Out-File "$data\settings.json" -Encoding ascii
"window`t200`t100`t1200`t800`t0`ntab`t$site/a`tA`nactive`t$site/form`tForm`n" | Out-File "$data\session.txt" -Encoding ascii
$pages = Start-Process python -ArgumentList "`"$PSScriptRoot\..\tests\driver.py`"" -WindowStyle Hidden -PassThru
$drift = $null
try {
    $drift = Start-Process $Exe -ArgumentList '--data', "`"$data`"" -PassThru
    Test-That 'Drift opens in front' { (Get-Title) -like 'localhost - Form*' -and [Win]::Front() -eq $drift.Id } 15
    $window = $drift.MainWindowHandle

    Send-Keys $ctrl, $tab
    Test-That 'Ctrl+Tab works while a page has the keyboard' { (Get-Title) -like '*Page /a' }
    Send-Keys $ctrl, 0x44 12
    Test-That 'a held Ctrl+D duplicates once' { Start-Sleep 1; (Get-TabCount) -eq 3 } 4
    Send-Keys $ctrl, 0x57
    Send-Keys $ctrl, $shift, 0x43
    Test-That 'Ctrl+Shift+C copies the address' { (Get-Clipboard) -eq "$site/a" }
    Open-Address 'localhost:8771/typed'
    Test-That 'Ctrl+L, an address and Enter' { (Get-Title) -like '*Page /typed' }
    Send-Keys 0x22
    Open-Address 'localhost:8771/slow'
    Start-Sleep 1; Send-Keys $esc
    Test-That 'Escape stops a page that is loading' { Start-Sleep 5; (Get-Title) -notlike '*Page /slow' } 6

    Send-Keys $f11
    Test-That 'F11 fills the screen' { Test-Full }
    Send-Keys $f11
    Test-That 'and gives it back' { -not (Test-Full) }
    Open-Address 'localhost:8771/fullvideo'
    Start-Sleep 2; $r = Get-Rect; Send-Click ([int]($r.L + ($r.R - $r.L) * .6)) ([int]($r.T + ($r.B - $r.T) * .5))
    Test-That 'a page goes full screen on a click' { Test-Full }
    Send-Keys $esc
    Test-That 'and Escape brings it back' { -not (Test-Full) }

    $r = Get-Rect
    [void][Win]::SetCursorPos($r.L + 500, $r.T + 15); [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    foreach ($i in 1..10) { [void][Win]::SetCursorPos($r.L + 500 + 8 * $i, $r.T + 15 + 5 * $i); Start-Sleep -Milliseconds 20 }
    [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Test-That 'the title bar drags the window' { (Get-Rect).L -ge $r.L + 60 }

    [void][Win]::ShowWindow($window, 6)
    Start-Process $Exe -ArgumentList '--data', "`"$data`""
    Test-That 'a second launch brings the first window back' { [Win]::GetForegroundWindow() -eq $window }

    Open-Address 'localhost:8771/file.bin'
    Test-That 'a download asks where to save' { [Win]::FrontClass() -eq '#32770' }
    Send-Keys 0x0D
    Test-That 'and lands there' { Test-Path "$data\files\file.bin" }
    Send-Keys $ctrl, 0xBC
    'By hand: Settings, General, Save to, Change: pick a folder and see the row name it.'
} finally {
    if ($drift -and -not $drift.HasExited) { [void]$drift.CloseMainWindow(); if (-not $drift.WaitForExit(8000)) { $drift.Kill() } }
    Stop-Process -Id $pages.Id -ErrorAction SilentlyContinue
}
"$script:failed failed"
exit $script:failed
