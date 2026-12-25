# Puts the portable program, the Setup and their SHA-256 into dist\. Build first:
#   cargo build --release -p motter-app
# With -Part the two are made one after the other, so that the program can be signed before the Setup
# takes it in.
param([string]$Program, [ValidateSet('All', 'Program', 'Setup')][string]$Part = 'All')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$brand = [IO.File]::ReadAllText("$root\crates\core\src\brand.rs")
function Get-Constant($name) { [regex]::Match($brand, "const ${name}: &str = `"([^`"]+)`"").Groups[1].Value }
$name = Get-Constant 'NAME'
$file = Get-Constant 'FILE_NAME'
$company = (Get-Constant 'BY') -replace '^by ', ''
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
if ($Part -ne 'Setup' -and -not $Program) {
    $Program = "$root\tools\target\release\motter-app.exe", "$root\target\release\motter-app.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if ($Part -ne 'Setup' -and -not $Program) { throw 'Build the release program first.' }
$dist = (New-Item -ItemType Directory -Force "$root\dist").FullName
$portable = "$dist\$file-$version-windows-x86_64.exe"
if ($Part -ne 'Setup') {
    Copy-Item -LiteralPath $Program -Destination $portable -Force
    Copy-Item -LiteralPath "$root\THIRD_PARTY_LICENSES.txt" -Destination $dist -Force
    if ($Part -eq 'Program') { return Get-Item $portable | Select-Object Name, Length }
}
if (-not (Test-Path -LiteralPath $portable)) { throw 'Make the program first: -Part Program.' }
$inno = "$root\tools\inno\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 7\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $inno) { throw 'Inno Setup was not found.' }
$pictures = "$root\tools\target\setup-pictures"
& "$PSScriptRoot\setup-pictures.ps1" -Out $pictures
& $inno /Qp "/DPictures=$pictures" "/DName=$name" "/DVersion=$version" "/DCompany=$company" "/DProgram=$portable" "/DRoot=$root" "/DOutput=$file-$version-windows-x86_64-setup" "$root\packaging\setup.iss"
if ($LASTEXITCODE -ne 0) { throw 'The Setup could not be made.' }
Get-ChildItem $dist -Filter "$file-$version-*.exe" | ForEach-Object { '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name } | Set-Content "$dist\SHA256SUMS.txt" -Encoding ascii
Get-ChildItem $dist -File | Select-Object Name, Length
