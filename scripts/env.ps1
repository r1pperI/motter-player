# Makes the tools in tools/ usable in this PowerShell window only: . .\scripts\env.ps1
# Nothing outside the project folder is changed.
$root = Split-Path -Parent $PSScriptRoot
$tools = Join-Path $root 'tools'
$env:RUSTUP_HOME = Join-Path $tools 'rustup'
$env:CARGO_HOME = Join-Path $tools 'cargo'
$env:CARGO_TARGET_DIR = Join-Path $tools 'target'
$mingw = Get-ChildItem $tools -Directory -Filter 'llvm-mingw-*' | Select-Object -First 1
$env:PATH = @(
    (Join-Path $env:CARGO_HOME 'bin'),
    (Join-Path $tools 'git\cmd'),
    (Join-Path $mingw.FullName 'bin'),
    $env:PATH
) -join ';'

# Rust built for the same compiler family as llvm-mingw. GitHub builds with Microsoft's tools instead.
$env:RUSTUP_TOOLCHAIN = '1.100.1-x86_64-pc-windows-gnullvm'
# No separate libunwind.dll beside the program.
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS = '-C target-feature=+crt-static'
