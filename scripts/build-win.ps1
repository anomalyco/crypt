# Build out\blood-crypt.exe on Windows with the Blood SDK and WebSocket client pinned in scripts/b.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:OS -ne 'Windows_NT') { throw 'This build requires Windows.' }

# Copy into .blood, then rename: an interrupted copy is never taken for a complete one.
function Copy-Staged([string]$Source, [string]$Destination) {
    $staging = Join-Path '.blood' ('stage.' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $staging | Out-Null
    Copy-Item -LiteralPath $Source -Destination $staging -Recurse
    Move-Item -LiteralPath (Join-Path $staging (Split-Path -Leaf $Source)) -Destination $Destination
    Remove-Item -LiteralPath $staging
}

# SDK 3e3a92ed creates a staging file for VACUUM INTO only on POSIX, but two
# cleanup blocks still call unlink/lstat/link on Windows. Guard just those
# blocks in Crypt's private copy. Leave other SDK revisions and the original
# toolchain alone, including when the package directory is a junction.
function Protect-SqliteBuild {
    $shim = Join-Path $root 'pkg\sqlite\shim.c'
    $source = [IO.File]::ReadAllText($shim).Replace("`r`n", "`n")
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $digest = [BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($source))).Replace('-', '')
    } finally { $hash.Dispose() }
    if ($digest -ne 'e9368f53b188f62f129f4dd0adc7938f3e8745b748fd953774535f56c4ef6976') { return }
    if ((Resolve-Path -LiteralPath $sdk).ProviderPath -eq $root) {
        throw 'Use a separate project directory for Blood Crypt.'
    }
    foreach ($item in 'pkg', 'pkg\sqlite', $shim) {
        if ((Get-Item -LiteralPath $item).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Use a project-local copy of the Blood SDK packages for this Windows build.'
        }
    }
    $source = $source -replace '(?ms)^( +)if \(staging != NULL\) \{\n.*?^\1\}$', "#ifndef _WIN32`n`$0`n#endif"
    $temp = Join-Path $root ('.blood\shim.' + [Guid]::NewGuid().ToString('N'))
    [IO.File]::WriteAllText($temp, $source, [Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $temp -Destination $shim -Force
}

# As in scripts/b, relative BLOOD_SDK and BLOOD_SLACK are taken from the repository root.
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
Push-Location -LiteralPath $root
try {
    $slack = if ($env:BLOOD_SLACK) { $env:BLOOD_SLACK } else { '..\blood-slack' }
    $sdk = if ($env:BLOOD_SDK) { $env:BLOOD_SDK } else { Join-Path $slack '.toolchain\blood-3e3a92ed-6ad85ad3a' }
    $blood = Join-Path $sdk 'bin\blood.exe'
    if (-not (Test-Path -LiteralPath $blood -PathType Leaf)) {
        throw 'Set BLOOD_SDK to the Blood 0.0.4 SDK for Windows (bin\blood.exe and pkg).'
    }
    if (-not "$(& $blood --version)".StartsWith('blood 0.0.4 (#3e3a92ed,')) {
        throw 'Blood Crypt requires the 3e3a92ed toolchain.'
    }

    New-Item -ItemType Directory -Force -Path '.blood', 'libs', 'out' | Out-Null
    if (-not (Test-Path -LiteralPath 'pkg')) {
        foreach ($name in 'ui', 'sqlite') {
            if (-not (Test-Path -LiteralPath (Join-Path $sdk "pkg\$name") -PathType Container)) {
                throw 'The Blood SDK is missing ui or sqlite.'
            }
        }
        Copy-Staged (Join-Path $sdk 'pkg') 'pkg'
    }
    if (-not (Test-Path -LiteralPath 'libs\ws')) {
        if (-not (Test-Path -LiteralPath (Join-Path $slack 'libs\ws\package.blood') -PathType Leaf)) {
            throw 'Set BLOOD_SLACK to the Blood Slack checkout containing libs\ws.'
        }
        Copy-Staged (Join-Path $slack 'libs\ws') 'libs\ws'
    }
    # The digest scripts/b checks: SHA-256 of the `shasum -a 256` listing of these four files.
    $listing = ''
    foreach ($name in 'client.blood', 'codec.blood', 'types.blood', 'package.blood') {
        $listing += (Get-FileHash -LiteralPath (Join-Path 'libs\ws' $name) -Algorithm SHA256).Hash.ToLowerInvariant() + "  $name`n"
    }
    $sha256 = [System.Security.Cryptography.SHA256]::Create()
    $digest = -join ($sha256.ComputeHash([System.Text.Encoding]::ASCII.GetBytes($listing)) | ForEach-Object { $_.ToString('x2') })
    if ($digest -ne '57eae104fd80ffe17a89e1775f9dd53f583e19c8203eb80a2b7198b24ec3e99a') {
        throw 'Use libs\ws from blood-slack revision 2ddfebd135bd342f4aaa50497e1142c2d270b05a (LF line endings).'
    }

    Protect-SqliteBuild
    & $blood --db (Join-Path $root '.blood\store') --all-errors build crypt.main -o 'out\blood-crypt.exe' @args
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $code
