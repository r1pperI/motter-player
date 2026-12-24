# Does the program end when its window is closed? Starts several at once, each with an empty data
# folder of its own, closes them after 2 and after 24 seconds, open and minimized, and stops only
# those that it started.
param([string]$Program, [int]$Long = 24)
$root = Split-Path -Parent $PSScriptRoot
if (-not $Program) { $Program = "$root\tools\target\release\motter-app.exe" }
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public class CloseCheck {
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int how);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, int[] r);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
public delegate bool Each(IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(Each e, IntPtr l);
public static IntPtr Find(uint process) { IntPtr f = IntPtr.Zero; EnumWindows(delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); int[] r = new int[4]; if (p == process && IsWindowVisible(w) && GetWindowRect(w, r) && (r[2]-r[0]) > 300) f = w; return true; }, IntPtr.Zero); return f; }
}
'@
$before = $env:MOTTER_DATA_DIR
$all = foreach ($name in 'short open', 'short minimized', 'long open', 'long open 2', 'long minimized', 'long minimized 2') {
    $env:MOTTER_DATA_DIR = "$root\tools\test-data\$([guid]::NewGuid().ToString('N'))"
    [void](New-Item -ItemType Directory -Force $env:MOTTER_DATA_DIR)
    [pscustomobject]@{ Name = $name; Process = Start-Process $Program -PassThru; Window = [IntPtr]::Zero }
}
$env:MOTTER_DATA_DIR = $before
$bad = 0
try {
    Start-Sleep -Seconds 2
    foreach ($x in $all) {
        $x.Window = [CloseCheck]::Find($x.Process.Id)
        if ($x.Name -match 'minimized') { [void][CloseCheck]::ShowWindow($x.Window, 6) }
    }
    foreach ($group in 'short', 'long') {
        if ($group -eq 'long') { Start-Sleep -Seconds ($Long - 2) }
        $these = $all | Where-Object Name -like "$group*"
        foreach ($x in $these) { [void][CloseCheck]::PostMessage($x.Window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
        $watch = [Diagnostics.Stopwatch]::StartNew()
        foreach ($x in $these) {
            $ended = $x.Process.WaitForExit([Math]::Max(1, 4000 - $watch.ElapsedMilliseconds))
            "$($x.Name): ended $ended within $($watch.ElapsedMilliseconds) ms"
            if (-not $ended) { $bad++ }
        }
    }
} finally {
    foreach ($x in $all) { if (-not $x.Process.HasExited) { Stop-Process -Id $x.Process.Id -Force -Confirm:$false } }
}
if ($bad) { "$bad did not end"; exit 1 } else { 'all ended' }
