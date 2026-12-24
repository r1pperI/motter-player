# Walks through the real program: starts it with a data folder of its own, clicks, types and
# photographs only its window. Stops only the process it started.
#   .\scripts\walk.ps1 -Do 'click 670 590', 'wait 1', 'shot language'
# Steps: click X Y, right X Y, double X Y, key CODE, wait SECONDS, shot NAME, load SECONDS.
param([string]$Program, [string]$Data, [string[]]$Do)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Program) { $Program = "$root\tools\target\release\motter-app.exe" }
if (-not $Data) { $Data = "$root\tools\test-data\$([guid]::NewGuid().ToString('N'))" }
[void](New-Item -ItemType Directory -Force $Data, "$root\shots")
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public class Walk {
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint f);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, int[] r);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
public delegate bool Each(IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(Each e, IntPtr l);
public static IntPtr Find(uint process) { IntPtr f = IntPtr.Zero; EnumWindows(delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); int[] r = new int[4]; if (p == process && IsWindowVisible(w) && GetWindowRect(w, r) && (r[2]-r[0]) > 300) f = w; return true; }, IntPtr.Zero); return f; }
public static void Send(IntPtr w, uint m, int a, int b) { PostMessage(w, m, (IntPtr)a, (IntPtr)b); }
}
'@
[void][Walk]::SetProcessDPIAware()
$before = $env:MOTTER_DATA_DIR
$env:MOTTER_DATA_DIR = $Data
$p = Start-Process $Program -PassThru
$env:MOTTER_DATA_DIR = $before
try {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Milliseconds 50; $w = [Walk]::Find($p.Id) } while ($w -eq [IntPtr]::Zero -and $watch.Elapsed.TotalSeconds -lt 15 -and -not $p.HasExited)
    Start-Sleep -Milliseconds 700
    foreach ($step in $Do) {
        if ($p.HasExited) { throw "The program ended by itself, code $($p.ExitCode), before: $step" }
        $part = $step -split ' '
        switch ($part[0]) {
            { $_ -in 'click', 'right', 'double' } {
                $at = ([int]$part[2] -shl 16) -bor [int]$part[1]
                $down, $up, $with = if ($_ -eq 'right') { 0x204, 0x205, 2 } else { 0x201, 0x202, 1 }
                foreach ($i in 1..$(if ($_ -eq 'double') { 2 } else { 1 })) {
                    [Walk]::Send($w, 0x200, 0, $at); [Walk]::Send($w, $down, $with, $at); Start-Sleep -Milliseconds 40; [Walk]::Send($w, 0x200, $with, $at); [Walk]::Send($w, $up, 0, $at)
                    Start-Sleep -Milliseconds 60
                }
                Start-Sleep -Milliseconds 250
            }
            'wait' { Start-Sleep -Milliseconds ([int](1000 * [double]::Parse($part[1], [Globalization.CultureInfo]::InvariantCulture))) }
            'shot' {
                $r = New-Object int[] 4; [void][Walk]::GetWindowRect($w, $r)
                $image = New-Object Drawing.Bitmap ($r[2] - $r[0]), ($r[3] - $r[1])
                $g = [Drawing.Graphics]::FromImage($image); $dc = $g.GetHdc(); [void][Walk]::PrintWindow($w, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose()
                $image.Save("$root\shots\walk-$($part[1]).png"); $image.Dispose()
            }
            'load' {
                $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalMilliseconds; $t = [Diagnostics.Stopwatch]::StartNew()
                Start-Sleep -Seconds ([int]$part[1]); $p.Refresh()
                $used = ($p.TotalProcessorTime.TotalMilliseconds - $cpu) / $t.ElapsedMilliseconds * 100
                '{0:N2} % of one core, {1:N2} % of the processor, {2:N0} MB private, {3:N0} MB working set' -f $used, ($used / [Environment]::ProcessorCount), ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB)
            }
            default { throw "Unknown step: $step" }
        }
    }
    [Walk]::Send($w, 0x10, 0, 0)
    "ended by itself: $($p.WaitForExit(5000))"
} finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false }
    "data: $Data"
}
