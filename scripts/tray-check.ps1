# With "close to the tray" on: closing hides the window, a second start brings it back and ends by
# itself. Uses a data folder of its own and stops only what it started.
param([string]$Program)
$root = Split-Path -Parent $PSScriptRoot
if (-not $Program) { $Program = "$root\tools\target\release\motter-app.exe" }
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public class TrayCheck {
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, int[] r);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
public delegate bool Each(IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(Each e, IntPtr l);
public static IntPtr Find(uint process) { IntPtr f = IntPtr.Zero; EnumWindows(delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); int[] r = new int[4]; if (p == process && IsWindowVisible(w) && GetWindowRect(w, r) && (r[2]-r[0]) > 300) f = w; return true; }, IntPtr.Zero); return f; }
}
'@
$before = $env:MOTTER_DATA_DIR
$env:MOTTER_DATA_DIR = "$root\tools\test-data\$([guid]::NewGuid().ToString('N'))"
[void](New-Item -ItemType Directory -Force $env:MOTTER_DATA_DIR)
[IO.File]::WriteAllText("$env:MOTTER_DATA_DIR\settings.json", '{"language":"English","volume":0.0,"close_to_tray":true}')
$bad = 0
function Test-That($what, $good) { "$(if ($good) { 'ok ' } else { 'BAD' }) $what"; if (-not $good) { $script:bad++ } }
$first = Start-Process $Program -PassThru
try {
    Start-Sleep -Seconds 2
    $w = [TrayCheck]::Find($first.Id)
    Test-That 'the window opens' ($w -ne [IntPtr]::Zero)
    [void][TrayCheck]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    Start-Sleep -Seconds 2
    Test-That 'closing keeps the program' (-not $first.HasExited)
    Test-That 'closing hides the window' (-not [TrayCheck]::IsWindowVisible($w))
    $second = Start-Process $Program -PassThru
    Test-That 'a second start ends by itself' ($second.WaitForExit(4000))
    if (-not $second.HasExited) { Stop-Process -Id $second.Id -Force -Confirm:$false }
    Start-Sleep -Seconds 1
    Test-That 'and shows the window again' ([TrayCheck]::IsWindowVisible($w))
} finally {
    if (-not $first.HasExited) { Stop-Process -Id $first.Id -Force -Confirm:$false }
    $env:MOTTER_DATA_DIR = $before
}
if ($bad) { exit 1 }
