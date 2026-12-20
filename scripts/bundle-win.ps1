# Pack a Windows build of Crypt as a portable zip. Nothing is installed or registered.
# Note: scripts\build-win.ps1 produces out\blood-crypt.exe; this script stages it as inbox.exe
# inside Crypt-windows-<arch>.zip (override with CRYPT_APP_NAME / CRYPT_EXEC_NAME).
[CmdletBinding()]
param([string]$Binary)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$AppName = if ($env:CRYPT_APP_NAME) { $env:CRYPT_APP_NAME } else { 'Crypt' }
$ExecName = if ($env:CRYPT_EXEC_NAME) { $env:CRYPT_EXEC_NAME } else { 'inbox' }

$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$out = Join-Path $root 'out'
if (-not $Binary) {
    $candidate = Join-Path $out 'blood-crypt.exe'
    $alt = Join-Path $out 'inbox.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { $Binary = $candidate }
    elseif (Test-Path -LiteralPath $alt -PathType Leaf) { $Binary = $alt }
    else { $Binary = $candidate }
}
if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
    throw 'Run scripts\build-win.ps1 first, or pass -Binary with a Windows build of blood-crypt.exe.'
}
$Binary = (Resolve-Path -LiteralPath $Binary).ProviderPath

# The DOS, COFF and optional headers: a 64-bit Windows program, not a DLL, for x64 or ARM64.
# A macOS or Linux build stops here.
function Get-WindowsArch([byte[]]$Image) {
    if ($Image.Length -lt 64 -or $Image[0] -ne 0x4D -or $Image[1] -ne 0x5A) { return $null }
    $pe = [System.BitConverter]::ToInt32($Image, 60)
    if ($pe -lt 64 -or $pe + 26 -gt $Image.Length) { return $null }
    if ([System.BitConverter]::ToUInt32($Image, $pe) -ne 0x4550) { return $null }
    if (([System.BitConverter]::ToUInt16($Image, $pe + 22) -band 0x2002) -ne 0x0002) { return $null }
    if ([System.BitConverter]::ToUInt16($Image, $pe + 24) -ne 0x020B) { return $null }
    $machine = [System.BitConverter]::ToUInt16($Image, $pe + 4)
    if ($machine -eq 0x8664) { return 'x64' }
    if ($machine -eq 0xAA64) { return 'arm64' }
    return $null
}
$arch = Get-WindowsArch ([System.IO.File]::ReadAllBytes($Binary))
if ($null -eq $arch) { throw "$Binary is not a Windows x64 or ARM64 executable." }

# Zip a staged folder that holds the packaged executable, then move the finished zip into place.
$name = "$AppName-windows-$arch"
$zip = Join-Path $out "$name.zip"
$stage = Join-Path $out ('.bundle.' + [Guid]::NewGuid().ToString('N'))
$folder = Join-Path $stage $name
New-Item -ItemType Directory -Force -Path $folder | Out-Null
try {
    Copy-Item -LiteralPath $Binary -Destination (Join-Path $folder "$ExecName.exe")
    $fontsSrc = Join-Path (Join-Path $root 'assets') 'fonts'
    if (Test-Path -LiteralPath $fontsSrc -PathType Container) {
        $fontsDst = Join-Path $folder 'fonts'
        New-Item -ItemType Directory -Force -Path $fontsDst | Out-Null
        Copy-Item -Path (Join-Path $fontsSrc '*.ttf') -Destination $fontsDst
        $lic = Join-Path $fontsSrc 'LICENSE.txt'
        if (Test-Path -LiteralPath $lic -PathType Leaf) { Copy-Item -LiteralPath $lic -Destination $fontsDst }
    }
    if (Test-Path -LiteralPath (Join-Path $root 'web\dist\index.html') -PathType Leaf) {
        $webDst = Join-Path $folder 'web'
        New-Item -ItemType Directory -Force -Path $webDst | Out-Null
        Copy-Item -Path (Join-Path $root 'web\dist\*') -Destination $webDst -Recurse -Force
    }
    Compress-Archive -LiteralPath $folder -DestinationPath "$folder.zip"
    Move-Item -LiteralPath "$folder.zip" -Destination $zip -Force
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
Write-Output $zip
