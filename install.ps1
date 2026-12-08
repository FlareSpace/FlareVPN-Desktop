$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = 'FlareSpace/FlareVPN-Desktop'
$releaseApi = "https://api.github.com/repos/$repo/releases/latest"

function step($message) {
    Write-Host ":: $message" -ForegroundColor Yellow
}

function ok($message) {
    Write-Host "  + $message" -ForegroundColor Green
}

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

    if ($env:OS -ne 'Windows_NT') {
        throw 'this installer supports Windows only'
    }

    step 'Resolving the latest release'
    $release = Invoke-RestMethod -Uri $releaseApi -Headers @{ 'User-Agent' = 'FlareVPN-Installer' }
    $asset = $release.assets |
        Where-Object { $_.name -eq 'FlareVPN-windows-x64-setup.exe' } |
        Select-Object -First 1
    if (-not $asset) {
        $asset = $release.assets |
            Where-Object { $_.name -like '*windows-x64-setup.exe' } |
            Select-Object -First 1
    }
    if (-not $asset) {
        throw 'the latest release has no Windows installer'
    }
    ok "$($release.tag_name) - $($asset.name)"

    $installer = Join-Path ([IO.Path]::GetTempPath()) $asset.name
    step "Downloading $($asset.name)"
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $installer -UseBasicParsing
    ok "$([math]::Round((Get-Item $installer).Length / 1MB)) MB"

    $sumsAsset = $release.assets |
        Where-Object { $_.name -eq 'SHA256SUMS' } |
        Select-Object -First 1
    if (-not $sumsAsset) {
        throw 'the latest release does not publish SHA256SUMS'
    }

    step 'Verifying download'
    $sums = Join-Path ([IO.Path]::GetTempPath()) 'flarevpn-SHA256SUMS'
    Invoke-WebRequest -Uri $sumsAsset.browser_download_url -OutFile $sums -UseBasicParsing
    $expected = $null
    foreach ($line in Get-Content -LiteralPath $sums) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$') {
            $name = $matches[2] -replace '^\./', ''
            if ($name -eq $asset.name) {
                $expected = $matches[1].ToLowerInvariant()
                break
            }
        }
    }
    Remove-Item -LiteralPath $sums -Force -ErrorAction SilentlyContinue
    if (-not $expected) {
        throw "no checksum listed for $($asset.name)"
    }
    $actual = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "checksum mismatch for $($asset.name)"
    }
    ok 'checksum verified'

    step 'Installing Flare VPN'
    Unblock-File -Path $installer -ErrorAction SilentlyContinue
    $process = Start-Process -FilePath $installer `
        -ArgumentList '/SILENT', '/NORESTART', '/CLOSEAPPLICATIONS' `
        -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        throw "installer exited with code $($process.ExitCode)"
    }
    Remove-Item $installer -Force -ErrorAction SilentlyContinue

    ok "Flare VPN $($release.tag_name.TrimStart('v')) is installed"
    Write-Host '  Launch it from the Start menu.'
    Write-Host ''
}
catch {
    if ($installer -and (Test-Path -LiteralPath $installer)) {
        Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue
    }
    Write-Host "error: $($_.Exception.Message)" -ForegroundColor Red
    # Keeping the caller session alive when the script runs through Invoke-Expression.
    if ($PSCommandPath) {
        exit 1
    }
    return
}
