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
$rcFile = Join-Path $root 'client\win\crypt.rc'
foreach ($f in @($gui, $ctl, $ico, $rcFile, (Join-Path $WebDir 'index.html'))) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw "Missing required input: $f" }
}

function Find-ResourceCompiler {
    $llvmRc = Get-Command llvm-rc.exe -ErrorAction SilentlyContinue
    if ($llvmRc) { return @{ Kind = 'llvm-rc'; Path = $llvmRc.Source } }
    $rcCmd = Get-Command rc.exe -ErrorAction SilentlyContinue
    if ($rcCmd) { return @{ Kind = 'rc'; Path = $rcCmd.Source } }
    if ($env:ProgramFiles) {
        $llvmCand = Join-Path $env:ProgramFiles 'LLVM\bin\llvm-rc.exe'
        if (Test-Path -LiteralPath $llvmCand -PathType Leaf) { return @{ Kind = 'llvm-rc'; Path = $llvmCand } }
    }
    $pf86 = ${env:ProgramFiles(x86)}
    if ($pf86) {
        $kitsBin = Join-Path $pf86 'Windows Kits\10\bin'
        if (Test-Path -LiteralPath $kitsBin -PathType Container) {
            $verDirs = @(Get-ChildItem -LiteralPath $kitsBin -Directory |
                Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
                Sort-Object { [version]$_.Name } -Descending)
            foreach ($d in $verDirs) {
                $cand = Join-Path $d.FullName 'x64\rc.exe'
                if (Test-Path -LiteralPath $cand -PathType Leaf) { return @{ Kind = 'rc'; Path = $cand } }
            }
        }
    }
    return $null
}

function Convert-PeRvaToOffset([byte[]]$Image, [int64]$SecOff, [int]$NumSec, [int64]$Rva, [int64]$Length) {
    if ($Rva -le 0 -or $Length -lt 0) { return -1L }
    for ($i = 0; $i -lt $NumSec; $i++) {
        $s = $SecOff + ([int64]$i * 40L)
        $vaddr = [int64][BitConverter]::ToUInt32($Image, [int]($s + 12L))
        $rawSize = [int64][BitConverter]::ToUInt32($Image, [int]($s + 16L))
        $rawPtr = [int64][BitConverter]::ToUInt32($Image, [int]($s + 20L))
        $delta = $Rva - $vaddr
        if ($delta -ge 0L -and ($delta + $Length) -le $rawSize -and ($rawPtr + $delta + $Length) -le [int64]$Image.Length) {
            return ($rawPtr + $delta)
        }
    }
    return -1L
}

function Test-PeHasGroupIcon([byte[]]$Image, [int64]$IconId) {
    $highBit = [int64]0x80000000L
    $offMask = [int64]0x7FFFFFFFL
    if ($Image.Length -lt 64 -or $Image[0] -ne 0x4D -or $Image[1] -ne 0x5A) { return $false }
    $peOff = [int64][BitConverter]::ToInt32($Image, 0x3C)
    if ($peOff -lt 64L -or ($peOff + 24L) -gt [int64]$Image.Length) { return $false }
    if ([BitConverter]::ToUInt32($Image, [int]$peOff) -ne 0x00004550) { return $false }
    $numSec = [int][BitConverter]::ToUInt16($Image, [int]($peOff + 6L))
    $optSize = [int64][BitConverter]::ToUInt16($Image, [int]($peOff + 20L))
    $optOff = $peOff + 24L
    if ($optSize -lt 136L -or ($optOff + $optSize) -gt [int64]$Image.Length) { return $false }
    if ([BitConverter]::ToUInt16($Image, [int]$optOff) -ne 0x020B) { return $false }
    $numDirs = [int64][BitConverter]::ToUInt32($Image, [int]($optOff + 108L))
    if ($numDirs -lt 3L) { return $false }
    $rsrcRva = [int64][BitConverter]::ToUInt32($Image, [int]($optOff + 128L))
    $rsrcSize = [int64][BitConverter]::ToUInt32($Image, [int]($optOff + 132L))
    if ($rsrcRva -le 0L -or $rsrcSize -lt 16L) { return $false }
    $secOff = $optOff + $optSize
    if (($secOff + ([int64]$numSec * 40L)) -gt [int64]$Image.Length) { return $false }
    $rsrcBase = Convert-PeRvaToOffset $Image $secOff $numSec $rsrcRva $rsrcSize
    if ($rsrcBase -lt 0L) { return $false }

    $findIdSubdir = {
        param([int64]$DirRel, [int64]$WantId)
        if ($DirRel -lt 0L -or ($DirRel + 16L) -gt $rsrcSize) { return -1L }
        $d = $rsrcBase + $DirRel
        $named = [int64][BitConverter]::ToUInt16($Image, [int]($d + 12L))
        $ids = [int64][BitConverter]::ToUInt16($Image, [int]($d + 14L))
        $total = $named + $ids
        if (($DirRel + 16L + ($total * 8L)) -gt $rsrcSize) { return -1L }
        for ($j = $named; $j -lt $total; $j++) {
            $e = $d + 16L + ($j * 8L)
            $entryId = [int64][BitConverter]::ToUInt32($Image, [int]$e)
            $target = [int64][BitConverter]::ToUInt32($Image, [int]($e + 4L))
            if (($entryId -band $highBit) -eq 0L -and $entryId -eq $WantId -and ($target -band $highBit) -ne 0L) {
                return ($target -band $offMask)
            }
        }
        return -1L
    }

    $iconTypeRel = & $findIdSubdir 0L 3L
    if ($iconTypeRel -lt 0L) { return $false }
    $hasIconLeaf = {
        param([int64]$ImgId, [int64]$WantBytes)
        if ($ImgId -lt 1L -or $WantBytes -lt 1L) { return $false }
        $imgRel = & $findIdSubdir $iconTypeRel $ImgId
        if ($imgRel -lt 0L -or ($imgRel + 16L) -gt $rsrcSize) { return $false }
        $imgLangDir = $rsrcBase + $imgRel
        $imgLangTotal = [int64][BitConverter]::ToUInt16($Image, [int]($imgLangDir + 12L)) +
                        [int64][BitConverter]::ToUInt16($Image, [int]($imgLangDir + 14L))
        if ($imgLangTotal -lt 1L -or ($imgRel + 16L + ($imgLangTotal * 8L)) -gt $rsrcSize) { return $false }
        for ($n = 0L; $n -lt $imgLangTotal; $n++) {
            $ile = $imgLangDir + 16L + ($n * 8L)
            $imgLeaf = [int64][BitConverter]::ToUInt32($Image, [int]($ile + 4L))
            if (($imgLeaf -band $highBit) -ne 0L -or ($imgLeaf + 16L) -gt $rsrcSize) { continue }
            $ide = $rsrcBase + $imgLeaf
            $imgRva = [int64][BitConverter]::ToUInt32($Image, [int]$ide)
            $imgSize = [int64][BitConverter]::ToUInt32($Image, [int]($ide + 4L))
            if ($imgSize -lt $WantBytes) { continue }
            if ((Convert-PeRvaToOffset $Image $secOff $numSec $imgRva $imgSize) -ge 0L) { return $true }
        }
        return $false
    }

    $typeRel = & $findIdSubdir 0L 14L
    if ($typeRel -lt 0L) { return $false }
    $nameRel = & $findIdSubdir $typeRel $IconId
    if ($nameRel -lt 0L -or ($nameRel + 16L) -gt $rsrcSize) { return $false }
    $langDir = $rsrcBase + $nameRel
    $langTotal = [int64][BitConverter]::ToUInt16($Image, [int]($langDir + 12L)) +
                 [int64][BitConverter]::ToUInt16($Image, [int]($langDir + 14L))
    if ($langTotal -lt 1L -or ($nameRel + 16L + ($langTotal * 8L)) -gt $rsrcSize) { return $false }
    for ($k = 0L; $k -lt $langTotal; $k++) {
        $le = $langDir + 16L + ($k * 8L)
        $leafTarget = [int64][BitConverter]::ToUInt32($Image, [int]($le + 4L))
        if (($leafTarget -band $highBit) -ne 0L) { continue }
        if (($leafTarget + 16L) -gt $rsrcSize) { continue }
        $de = $rsrcBase + $leafTarget
        $dataRva = [int64][BitConverter]::ToUInt32($Image, [int]$de)
        $dataSize = [int64][BitConverter]::ToUInt32($Image, [int]($de + 4L))
        if ($dataSize -lt 6L) { continue }
        $dataOff = Convert-PeRvaToOffset $Image $secOff $numSec $dataRva $dataSize
        if ($dataOff -lt 0L) { continue }
        $grpReserved = [BitConverter]::ToUInt16($Image, [int]$dataOff)
        $grpType = [BitConverter]::ToUInt16($Image, [int]($dataOff + 2L))
        $grpCount = [int64][BitConverter]::ToUInt16($Image, [int]($dataOff + 4L))
        if ($grpReserved -ne 0 -or $grpType -ne 1 -or $grpCount -lt 1L -or $dataSize -lt (6L + ($grpCount * 14L))) {
            continue
        }
        $allPresent = $true
        for ($m = 0L; $m -lt $grpCount; $m++) {
            $ge = $dataOff + 6L + ($m * 14L)
            $wantBytes = [int64][BitConverter]::ToUInt32($Image, [int]($ge + 8L))
            $imgId = [int64][BitConverter]::ToUInt16($Image, [int]($ge + 12L))
            if (-not (& $hasIconLeaf $imgId $wantBytes)) {
                $allPresent = $false
                break
            }
        }
        if ($allPresent) { return $true }
    }
    return $false
}

$version = if ($env:CRYPT_RELEASE_VERSION) { $env:CRYPT_RELEASE_VERSION } else { (Get-Content -LiteralPath (Join-Path $root 'VERSION') -Raw).Trim() }
$commit = if ($env:GITHUB_SHA) { $env:GITHUB_SHA } else { 'unknown' }

function Find-VcRuntimeDll([string]$Arch) {
    $roots = @()
    if ($env:VCToolsRedistDir -and (Test-Path -LiteralPath $env:VCToolsRedistDir -PathType Container)) {
        $roots += $env:VCToolsRedistDir
    }
    $pf86 = ${env:ProgramFiles(x86)}
    if ($pf86) {
        $vswhere = Join-Path $pf86 'Microsoft Visual Studio\Installer\vswhere.exe'
        if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
            $global:LASTEXITCODE = 0
            $vsOut = @(& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
            if ($LASTEXITCODE -eq 0 -and $vsOut.Count -gt 0) {
                $vsPath = ([string]$vsOut[0]).Trim()
                if ($vsPath) {
                    $redistBase = Join-Path $vsPath 'VC\Redist\MSVC'
                    if (Test-Path -LiteralPath $redistBase -PathType Container) {
                        $verDirs = @(Get-ChildItem -LiteralPath $redistBase -Directory |
                            Where-Object { $_.Name -match '^\d+\.\d+\.\d+(\.\d+)?$' } |
                            Sort-Object { [version]$_.Name } -Descending)
                        foreach ($d in $verDirs) { $roots += $d.FullName }
                        $tagDirs = @(Get-ChildItem -LiteralPath $redistBase -Directory -Filter 'v14*' | Sort-Object Name -Descending)
                        foreach ($d in $tagDirs) { $roots += $d.FullName }
                    }
                }
            }
        }
    }
    foreach ($r in $roots) {
        $archDir = Join-Path $r $Arch
        if (-not (Test-Path -LiteralPath $archDir -PathType Container)) { continue }
        $crtDirs = @(Get-ChildItem -LiteralPath $archDir -Directory -Filter 'Microsoft.VC14*.CRT' | Sort-Object Name -Descending)
        foreach ($c in $crtDirs) {
            $cand = Join-Path $c.FullName 'vcruntime140.dll'
            if (Test-Path -LiteralPath $cand -PathType Leaf) { return $cand }
        }
    }
    return $null
}

$vcrt = Find-VcRuntimeDll 'x64'
if (-not $vcrt) { throw 'Could not locate MSVC redistributable vcruntime140.dll (x64).' }
$vcrtSig = Get-AuthenticodeSignature -LiteralPath $vcrt
if ($vcrtSig.Status -ne 'Valid' -or -not $vcrtSig.SignerCertificate -or $vcrtSig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation\b') {
    throw "vcruntime140.dll failed Microsoft Authenticode check ($($vcrtSig.Status)): $vcrt"
}

$tmpBase = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$stage = Join-Path $tmpBase ('crypt-win-pkg-' + [Guid]::NewGuid().ToString('N'))
$pkgDir = Join-Path $stage 'package'
New-Item -ItemType Directory -Force -Path $pkgDir | Out-Null
try {
    Copy-Item -LiteralPath $gui -Destination (Join-Path $pkgDir 'inbox.exe')
    Copy-Item -LiteralPath $ctl -Destination (Join-Path $pkgDir 'inboxctl.exe')
    Copy-Item -LiteralPath $vcrt -Destination (Join-Path $pkgDir 'vcruntime140.dll')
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
    $global:LASTEXITCODE = 0
    & "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $pkgDir .
    if ($LASTEXITCODE -ne 0) { throw "tar.exe zip creation failed ($LASTEXITCODE)" }

    $rcTool = Find-ResourceCompiler
    if ($null -eq $rcTool) { throw 'Could not locate llvm-rc.exe or Windows SDK rc.exe.' }
    $iconRes = Join-Path $stage 'crypt.res'
    $global:LASTEXITCODE = 0
    if ($rcTool.Kind -eq 'llvm-rc') {
        & $rcTool.Path /no-preprocess /I $root /FO $iconRes $rcFile
    } else {
        & $rcTool.Path /nologo /i $root /fo $iconRes $rcFile
    }
    if ($LASTEXITCODE -ne 0) { throw "$($rcTool.Kind) failed on $rcFile ($LASTEXITCODE)" }

    $setup = Join-Path $OutDir 'Crypt-windows-x64-setup.exe'
    $env:INBOX_PAYLOAD_ZIP = $zip
    $env:INBOX_VERSION = $version
    $env:INBOX_APP_ID = 'ly.anoma.inbox'
    # Link the installer CRT statically so setup.exe runs on clean Windows without VC++ Redist.
    $global:LASTEXITCODE = 0
    & rustc --edition 2024 -O -C target-feature=+crt-static -C "link-arg=$iconRes" (Join-Path $PSScriptRoot 'win-installer.rs') -o $setup
    if ($LASTEXITCODE -ne 0) { throw "rustc failed for win-installer.rs ($LASTEXITCODE)" }
    if (-not (Test-PeHasGroupIcon ([IO.File]::ReadAllBytes($setup)) 1L)) {
        throw "Missing embedded RT_GROUP_ICON (type 14) resource ID 1 or referenced RT_ICON (type 3) in $setup"
    }

    $readobj = Get-Command llvm-readobj.exe -ErrorAction SilentlyContinue
    if ($readobj) {
        $global:LASTEXITCODE = 0
        $setupImp = @(& $readobj.Source --coff-imports $setup)
        if ($LASTEXITCODE -ne 0) { throw "llvm-readobj failed on $setup ($LASTEXITCODE)" }
        $setupDlls = @($setupImp |
            Select-String -Pattern '^\s*Name:\s*(.+)$' |
            ForEach-Object { $_.Matches[0].Groups[1].Value.Trim() } |
            Sort-Object -Unique)
        if ($setupDlls -match '(?i)^vcruntime140(_1)?\.dll$') {
            throw "setup.exe must not depend on dynamic VCRUNTIME: $($setupDlls -join ', ')"
        }
    }

    foreach ($file in @($zip, $setup)) {
        $h = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
        Write-Host ("{0}: {1} bytes, sha256 {2}" -f (Split-Path -Leaf $file), (Get-Item -LiteralPath $file).Length, $h)
    }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}
