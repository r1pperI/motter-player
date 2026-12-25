# Puts the files that came back from SignPath in the place of the unsigned ones in dist\. Stops when a
# signature is missing or broken, so that nothing unsigned is published by mistake.
param([string]$From = "$(Split-Path -Parent $PSScriptRoot)\signed")
$ErrorActionPreference = 'Stop'
$dist = "$(Split-Path -Parent $PSScriptRoot)\dist"
$files = @(Get-ChildItem -LiteralPath $From -Filter *.exe -File)
if (-not $files) { throw 'Nothing came back from the signing.' }
foreach ($file in $files) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
    if ($signature.Status -ne 'Valid') { throw "$($file.Name): the signature is $($signature.Status)." }
    if (-not (Test-Path -LiteralPath "$dist\$($file.Name)")) { throw "$($file.Name) was not made here." }
    Move-Item -LiteralPath $file.FullName -Destination "$dist\$($file.Name)" -Force
    "$($file.Name): signed by $($signature.SignerCertificate.Subject)"
}