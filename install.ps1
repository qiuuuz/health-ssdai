# HEALTH-SSDAI (ssdai) Windows One-Line Installer
# Usage: irm https://raw.githubusercontent.com/qiuuuz/HEALTH-SSDAI/main/install.ps1 | iex

$ErrorActionPreference = "Stop"

$Repo = if ($env:SSDAI_REPO) { $env:SSDAI_REPO } else { "qiuuuz/HEALTH-SSDAI" }
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\ssdai"
$Target = "x86_64-pc-windows-msvc"
$ArchiveName = "ssdai-$Target.zip"

Write-Host "?? Installing HEALTH-SSDAI (ssdai) from $Repo..." -ForegroundColor Cyan

$ReleaseUrl = "https://api.github.com/repos/$Repo/releases/latest"
$Release = Invoke-RestMethod -Uri $ReleaseUrl -Headers @{ "User-Agent" = "ssdai-installer" }
$Tag = $Release.tag_name
$DownloadBase = "https://github.com/$Repo/releases/download/$Tag"

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("ssdai-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $ArchiveName
    $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"

    Write-Host "  Downloading $ArchiveName ($Tag)..." -ForegroundColor DarkGray
    Invoke-WebRequest -Uri "$DownloadBase/$ArchiveName" -OutFile $ZipPath

    try {
        Invoke-WebRequest -Uri "$DownloadBase/SHA256SUMS.txt" -OutFile $SumsPath
        $ExpectedLine = (Get-Content $SumsPath | Where-Object { $_ -match [regex]::Escape($ArchiveName) } | Select-Object -First 1)
        if ($ExpectedLine) {
            $ExpectedHash = ($ExpectedLine -split "\s+")[0].ToLower()
            $ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
            if ($ActualHash -ne $ExpectedHash) {
                throw "SHA256 checksum mismatch! Expected $ExpectedHash, got $ActualHash"
            }
            Write-Host "  ? SHA256 checksum verified." -ForegroundColor Green
        }
    } catch {
        Write-Warning "Skipping checksum check: $($_.Exception.Message)"
    }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Expand-Archive -Path $ZipPath -DestinationPath $InstallDir -Force

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $UserPath -or ($UserPath -notlike "*$InstallDir*")) {
        $NewPath = if ($UserPath) { "$UserPath;$InstallDir" } else { $InstallDir }
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$env:Path;$InstallDir"
        Write-Host "  ? Added $InstallDir to User PATH." -ForegroundColor Green
    }

    Write-Host "`n? Installed ssdai $Tag to $InstallDir\ssdai.exe" -ForegroundColor Green
    Write-Host "   Try now:  ssdai check   or   ssdai top --demo" -ForegroundColor Cyan
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
