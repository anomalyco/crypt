# Installs Crypt (the Inbox mail app) for this user, with no administrator:
#   irm https://github.com/anomalyco/crypt/releases/latest/download/install-windows.ps1 | iex
# Settings are environment variables, since iex takes no parameters:
#   CRYPT_FROM       a folder or https base URL holding Crypt-windows-x64-setup.exe and SHA256SUMS
#                    (default: the latest GitHub release)
#   CRYPT_UNINSTALL  1 removes Inbox again; your mail stays
# Run as a file, any arguments go on to setup.exe (--install-dir DIR, --reg-root SUBKEY, ...).
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $file = 'Crypt-windows-x64-setup.exe'
    $from = $env:CRYPT_FROM
    if (-not $from) { $from = 'https://github.com/anomalyco/crypt/releases/latest/download' }
    $from = $from.TrimEnd('/', '\')

    if ($env:CRYPT_UNINSTALL -eq '1') {
        $dir = Join-Path $env:LOCALAPPDATA 'Programs\Inbox'
        for ($i = 0; $i -lt $args.Count - 1; $i++) {
            if ($args[$i] -eq '--install-dir') { $dir = $args[$i + 1] }
        }
        $uninstaller = Join-Path $dir 'uninstall.exe'
        if (-not (Test-Path -LiteralPath $uninstaller)) {
            Write-Output "Crypt isn't installed in $dir."
            return
        }
        & $uninstaller --uninstall @args
        if ($LASTEXITCODE -ne 0) { throw "Crypt wasn't uninstalled (uninstall.exe exited $LASTEXITCODE)." }
        return
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('crypt-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        foreach ($name in @($file, 'SHA256SUMS')) {
            $to = Join-Path $tmp $name
            if ($from -match '^https://') {
                # Windows PowerShell 5.1 may not offer TLS 1.2 by itself.
                [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
                Invoke-WebRequest -UseBasicParsing -Uri "$from/$name" -OutFile $to
            } elseif ($from -match '^[A-Za-z][A-Za-z0-9+.-]*://') {
                throw "CRYPT_FROM must be a folder or an https URL, not $from"
            } else {
                Copy-Item -LiteralPath (Join-Path $from $name) -Destination $to
            }
        }
        $want = $null
        foreach ($line in Get-Content -LiteralPath (Join-Path $tmp 'SHA256SUMS')) {
            if ($line -match '^([0-9A-Fa-f]{64}) [ *](.+)$' -and $Matches[2].Trim() -eq $file) {
                $want = $Matches[1].ToLowerInvariant()
            }
        }
        if (-not $want) { throw "SHA256SUMS has no line for $file; nothing was installed." }
        $setup = Join-Path $tmp $file
        $got = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($got -ne $want) { throw "$file doesn't match SHA256SUMS; nothing was installed." }
        Write-Output "Downloaded $file; its SHA-256 matches."
        & $setup @args
        if ($LASTEXITCODE -ne 0) { throw "Crypt wasn't installed (setup.exe exited $LASTEXITCODE)." }
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
} @args
