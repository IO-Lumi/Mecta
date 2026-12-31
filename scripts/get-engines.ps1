# Downloads the proxy engines Mecta launches into %APPDATA%\Mecta\bin.
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\get-engines.ps1 [-Force]
param([switch]$Force)

$ErrorActionPreference = 'Stop'
$bin = Join-Path $env:APPDATA 'Mecta\bin'
New-Item -ItemType Directory -Force -Path $bin | Out-Null

$targets = @(
    @{ Repo = 'SagerNet/sing-box'; Exe = 'sing-box.exe' },
    @{ Repo = 'XTLS/Xray-core';     Exe = 'xray.exe' }
)

foreach ($target in $targets) {
    $dest = Join-Path $bin $target.Exe
    if ((Test-Path $dest) -and -not $Force) {
        Write-Host "skip  $($target.Exe) (already in $bin)"
        continue
    }
    $headers = @{ 'User-Agent' = 'mecta-setup' }
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$($target.Repo)/releases/latest" -Headers $headers
    if ($target.Exe -eq 'sing-box.exe') {
        $version = $release.tag_name.TrimStart('v')
        $asset = $release.assets | Where-Object { $_.name -eq "sing-box-$version-windows-amd64.zip" } | Select-Object -First 1
    } else {
        $asset = $release.assets | Where-Object { $_.name -eq 'Xray-windows-64.zip' } | Select-Object -First 1
    }
    if (-not $asset) { throw "No Windows x64 asset in $($target.Repo) $($release.tag_name)" }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("mecta-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    try {
        $zip = Join-Path $tmp 'engine.zip'
        Write-Host "fetch $($asset.browser_download_url)"
        Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $zip -UseBasicParsing
        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $exe = Get-ChildItem $tmp -Recurse -Filter $target.Exe | Select-Object -First 1
        if (-not $exe) { throw "$($target.Exe) not found in archive" }
        Copy-Item $exe.FullName $dest -Force
        Write-Host "ok    $dest ($($release.tag_name))"
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# Xray's Windows TUN inbound loads Wintun next to xray.exe.
# The official signed x64 DLL and its license are extracted from a pinned archive.
$wintun = Join-Path $bin 'wintun.dll'
if ($Force -or !(Test-Path -LiteralPath $wintun)) {
    $zip = Join-Path ([IO.Path]::GetTempPath()) ("mecta-wintun-" + [Guid]::NewGuid().ToString('N') + '.zip')
    try {
        Invoke-WebRequest -Uri 'https://www.wintun.net/builds/wintun-0.14.1.zip' -OutFile $zip -UseBasicParsing
        $expected = '07C256185D6EE3652E09FA55C0B673E2624B565E02C4B9091C79CA7D2F24EF51'
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) {
            throw 'Wintun archive checksum mismatch'
        }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [IO.Compression.ZipFile]::OpenRead($zip)
        try {
            foreach ($entry in @(
                @{ Name = 'wintun/bin/amd64/wintun.dll'; Destination = $wintun },
                @{ Name = 'wintun/LICENSE.txt'; Destination = (Join-Path $bin 'wintun-LICENSE.txt') }
            )) {
                $item = $archive.GetEntry($entry.Name)
                if (!$item) { throw "Missing archive entry $($entry.Name)" }
                [IO.Compression.ZipFileExtensions]::ExtractToFile($item, $entry.Destination, $true)
            }
        } finally { $archive.Dispose() }
        Write-Host "ok    $wintun"
    } finally {
        if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    }
}
