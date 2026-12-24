# Starts the program with an empty data folder of its own, photographs only its window and measures
# processor and memory. Stops only the process it started. Usage: .\scripts\measure.ps1 [-Seconds 20]
param([string]$Program, [int]$Seconds = 20, [string]$Picture, [string]$Data)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Program) { $Program = "$root\tools\target\release\motter-app.exe" }
if (-not $Picture) { $Picture = "$root\shots\window.png" }
if (-not $Data) { $Data = "$root\tools\test-data\$([guid]::NewGuid().ToString('N'))" }
[void](New-Item -ItemType Directory -Force $Data, (Split-Path $Picture))
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace Own -Name Window -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr w, int[] r);
[DllImport("user32.dll")] public static extern bool PrintWindow(System.IntPtr w, System.IntPtr dc, uint flags);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr w, int how);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr w, uint m, System.IntPtr a, System.IntPtr b);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr w);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr w, out uint p);
public delegate bool Each(System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(Each e, System.IntPtr l);
// The largest visible window: the program also has small hidden ones.
public static System.IntPtr Find(uint process) {
    System.IntPtr found = System.IntPtr.Zero; int most = 10000;
    EnumWindows(delegate(System.IntPtr w, System.IntPtr l) {
        uint p; GetWindowThreadProcessId(w, out p); int[] r = new int[4];
        if (p == process && IsWindowVisible(w) && GetWindowRect(w, r) && (r[2]-r[0])*(r[3]-r[1]) > most) { most = (r[2]-r[0])*(r[3]-r[1]); found = w; }
        return true;
    }, System.IntPtr.Zero);
    return found;
}
'@
[void][Own.Window]::SetProcessDPIAware()
$before = $env:MOTTER_DATA_DIR
$env:MOTTER_DATA_DIR = $Data
$watch = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process $Program -PassThru
$env:MOTTER_DATA_DIR = $before
function Measure-Load($what) {
    $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalMilliseconds; $w = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $Seconds
    $p.Refresh()
    if ($p.HasExited) { throw "It ended by itself, code $($p.ExitCode)" }
    '{0}: {1:N2} % of one core, {2:N2} % of the processor, {3:N0} MB private, {4:N0} MB working set' -f $what,
        (100 * ($p.TotalProcessorTime.TotalMilliseconds - $cpu) / $w.ElapsedMilliseconds),
        (100 * ($p.TotalProcessorTime.TotalMilliseconds - $cpu) / $w.ElapsedMilliseconds / [Environment]::ProcessorCount),
        ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB)
}
try {
    $window = [IntPtr]::Zero
    while ($window -eq [IntPtr]::Zero -and $watch.Elapsed.TotalSeconds -lt 20 -and -not $p.HasExited) { Start-Sleep -Milliseconds 20; $window = [Own.Window]::Find($p.Id) }
    if ($p.HasExited) { throw "It ended by itself, code $($p.ExitCode)" }
    if ($window -eq [IntPtr]::Zero) { throw 'No window came within 20 s.' }
    "window after $($watch.ElapsedMilliseconds) ms"
    Start-Sleep -Seconds 3
    $r = New-Object int[] 4
    [void][Own.Window]::GetWindowRect($window, $r)
    $image = New-Object Drawing.Bitmap ($r[2] - $r[0]), ($r[3] - $r[1])
    $g = [Drawing.Graphics]::FromImage($image)
    $dc = $g.GetHdc()
    [void][Own.Window]::PrintWindow($window, $dc, 2)
    $g.ReleaseHdc($dc); $g.Dispose()
    $image.Save($Picture, [Drawing.Imaging.ImageFormat]::Png); $image.Dispose()
    "window $($r[2] - $r[0]) x $($r[3] - $r[1])"
    Measure-Load 'open'
    [void][Own.Window]::ShowWindow($window, 6)
    Measure-Load 'minimized'
    [void][Own.Window]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    "closed by itself: $($p.WaitForExit(8000))"
} finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false }
    "data folder: $Data"
    Get-ChildItem $Data -Recurse -File | ForEach-Object { "$($_.Length) $($_.Name)" }
}
