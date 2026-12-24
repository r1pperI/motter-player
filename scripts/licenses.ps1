# Writes THIRD_PARTY_LICENSES.txt from the libraries that go into the program on Windows and Mac.
# Stops when a library has a license that is not on the list. Run: .\scripts\licenses.ps1
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
$root = Split-Path -Parent $PSScriptRoot
$allowed = 'MIT', 'MIT-0', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib',
    'Unicode-3.0', 'Unicode-DFS-2016', 'MPL-2.0', '0BSD', 'CC0-1.0', 'Unlicense', 'BSL-1.0', 'CDLA-Permissive-2.0'

function Test-License([string]$text) {
    # Every part joined by AND needs one allowed choice among those joined by OR.
    foreach ($part in ($text -replace '/', ' OR ') -replace '[()]', '' -split ' AND ') {
        if (-not ($part -split ' OR ' | Where-Object { $allowed -contains $_.Trim() })) { return $false }
    }
    return $true
}

[Console]::OutputEncoding = [Text.Encoding]::UTF8
$used = @{}
$about = @{}
Push-Location $root
try {
    foreach ($target in 'x86_64-pc-windows-msvc', 'x86_64-pc-windows-gnullvm', 'aarch64-apple-darwin') {
        $data = (cargo metadata --format-version 1 --locked --filter-platform $target | Out-String) | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
        $nodes = @{}
        foreach ($node in $data.resolve.nodes) { $nodes[$node.id] = $node }
        foreach ($package in $data.packages) { $about[$package.id] = $package }
        # Only what is linked into the program: no tools for tests or for building.
        $todo = New-Object Collections.Stack
        foreach ($id in $data.workspace_members) { $todo.Push($id) }
        $seen = @{}
        while ($todo.Count) {
            $id = $todo.Pop()
            if ($seen[$id]) { continue }
            $seen[$id] = $true
            if ($about[$id].source) { $used[$id] = $about[$id] }
            foreach ($dep in $nodes[$id].deps) {
                if ($dep.dep_kinds | Where-Object { $null -eq $_.kind }) { $todo.Push($dep.pkg) }
            }
        }
    }
} finally { Pop-Location }

$bad = @()
$missing = @()
$texts = [ordered]@{}
foreach ($p in $used.Values | Sort-Object name, version) {
    if (-not $p.license -or -not (Test-License $p.license)) { $bad += "$($p.name) $($p.version): $($p.license)"; continue }
    $folder = Split-Path $p.manifest_path
    $files = @(Get-ChildItem -LiteralPath $folder -File | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)' -and $_.Extension -ne '.html' } | Sort-Object Name)
    if (-not $files) { $missing += "$($p.name) $($p.version): $($p.license)" }
    foreach ($file in $files) {
        $text = [IO.File]::ReadAllText($file.FullName).Replace("`r`n", "`n").Trim()
        if (-not $text) { continue }
        if (-not $texts.Contains($text)) { $texts[$text] = New-Object Collections.ArrayList }
        $name = "$($p.name) $($p.version)"
        if ($texts[$text] -notcontains $name) { [void]$texts[$text].Add($name) }
    }
}
if ($bad) { $bad; throw 'These licenses are not on the list.' }

$out = New-Object Text.StringBuilder
[void]$out.Append("This program uses the following libraries. Thanks to their authors.`n`n")
foreach ($p in $used.Values | Sort-Object name, version) {
    [void]$out.Append("$($p.name) $($p.version) - $($p.license)$(if ($p.repository) { " - $($p.repository)" })`n")
}
if ($missing) {
    [void]$out.Append("`nPackages that come without a file of their own for the license; the texts of these licenses are below:`n")
    foreach ($line in $missing) { [void]$out.Append("$line`n") }
}
foreach ($entry in $texts.GetEnumerator()) {
    [void]$out.Append("`n$('=' * 80)`n$($entry.Value -join ', ')`n$('=' * 80)`n`n$($entry.Key)`n")
}
[IO.File]::WriteAllText((Join-Path $root 'THIRD_PARTY_LICENSES.txt'), $out.ToString(), (New-Object Text.UTF8Encoding $false))
"$($used.Count) libraries, $($texts.Count) different texts, $($missing.Count) without a file"
$missing
