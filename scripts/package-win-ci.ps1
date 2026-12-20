# Package Windows x64 inbox.exe + inboxctl.exe + web/dist + Inter fonts + Inbox.ico
# into Crypt-windows-x64.zip and per-user Crypt-windows-x64-setup.exe (scripts/win-installer.rs).
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$BinDir,
    [Parameter(Mandatory=$true)][string]$WebDir,
    [Parameter(Mandatory=$true)][string]$OutDir
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$BinDir = (Resolve-Path -LiteralPath $BinDir).ProviderPath
$WebDir = (Resolve-Path -LiteralPath $WebDir).ProviderPath
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).ProviderPath

$gui = Join-Path $BinDir 'inbox.exe'
$ctl = Join-Path $BinDir 'inboxctl.exe'
$ico = Join-Path $root 'assets\Crypt.ico'
foreach ($f in @($gui, $ctl, $ico, (Join-Path $WebDir 'index.html'))) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw "Missing required input: $f" }
}

$version = if ($env:CRYPT_RELEASE_VERSION) { $env:CRYPT_RELEASE_VERSION } else { (Get-Content -LiteralPath (Join-Path $root 'VERSION') -Raw).Trim() }
$commit = if ($env:GITHUB_SHA) { $env:GITHUB_SHA } else { 'unknown' }

$stage = Join-Path $env:RUNNER_TEMP ('crypt-win-pkg-' + [Guid]::NewGuid().ToString('N'))
$pkgDir = Join-Path $stage 'package'
New-Item -ItemType Directory -Force -Path $pkgDir | Out-Null
try {
    Copy-Item -LiteralPath $gui -Destination (Join-Path $pkgDir 'inbox.exe')
    Copy-Item -LiteralPath $ctl -Destination (Join-Path $pkgDir 'inboxctl.exe')
    Copy-Item -LiteralPath $ico -Destination (Join-Path $pkgDir 'Inbox.ico')
    @("Crypt $version", $commit) | Set-Content -LiteralPath (Join-Path $pkgDir 'README.txt') -Encoding ASCII

    $fontsSrc = Join-Path $root 'assets\fonts'
    if (Test-Path -LiteralPath $fontsSrc -PathType Container) {
        $fontsDst = Join-Path $pkgDir 'fonts'
        New-Item -ItemType Directory -Force -Path $fontsDst | Out-Null
        Copy-Item -Path (Join-Path $fontsSrc '*.ttf') -Destination $fontsDst
        $lic = Join-Path $fontsSrc 'LICENSE.txt'
        if (Test-Path -LiteralPath $lic -PathType Leaf) { Copy-Item -LiteralPath $lic -Destination $fontsDst }
    }
    $webDst = Join-Path $pkgDir 'web'
    New-Item -ItemType Directory -Force -Path $webDst | Out-Null
    Copy-Item -Path (Join-Path $WebDir '*') -Destination $webDst -Recurse -Force

    $zip = Join-Path $OutDir 'Crypt-windows-x64.zip'
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    & "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $pkgDir .
    if ($LASTEXITCODE -ne 0) { throw "tar.exe zip creation failed ($LASTEXITCODE)" }

    $setup = Join-Path $OutDir 'Crypt-windows-x64-setup.exe'
    $env:INBOX_PAYLOAD_ZIP = $zip
    $env:INBOX_VERSION = $version
    $env:INBOX_APP_ID = 'ly.anoma.inbox'
    & rustc --edition 2024 -O (Join-Path $PSScriptRoot 'win-installer.rs') -o $setup
    if ($LASTEXITCODE -ne 0) { throw "rustc failed for win-installer.rs ($LASTEXITCODE)" }

    foreach ($file in @($zip, $setup)) {
        $h = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
        Write-Host ("{0}: {1} bytes, sha256 {2}" -f (Split-Path -Leaf $file), (Get-Item -LiteralPath $file).Length, $h)
    }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}