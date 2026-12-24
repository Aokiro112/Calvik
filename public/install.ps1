# Calvik One-Command Open-Source Installer (Windows PowerShell 5.1 / 7+)
# Usage: irm https://calvik.dev/install.ps1 | iex
$ErrorActionPreference = "Stop"

$CalvikHome = if ($env:CALVIK_HOME) { $env:CALVIK_HOME } else { Join-Path $env:USERPROFILE ".calvik" }
$CalvikRepo = if ($env:CALVIK_REPO) { $env:CALVIK_REPO } else { "https://github.com/Aokiro112/Calvik" }
$BinDir = Join-Path $CalvikHome "bin"

Write-Host "[calvik-install] Detecting Windows architecture..."
$Arch = if ([Environment]::Is64BitOperatingSystem) { "amd64" } else { throw "Calvik requires 64-bit Windows." }
Write-Host "[calvik-install] Platform: windows/$Arch"

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    throw "Docker Desktop (with WSL2 backend) is required. Install with: winget install -e --id Docker.DockerDesktop"
}
docker compose version | Out-Null
Write-Host "[calvik-install] Verified Docker & Docker Compose v2."

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $CalvikHome ".calvik-data") | Out-Null

$EnvFile = Join-Path $CalvikHome ".env"
if (-not (Test-Path $EnvFile)) {
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    $kekBytes = New-Object byte[] 32; $rng.GetBytes($kekBytes)
    $jwtBytes = New-Object byte[] 32; $rng.GetBytes($jwtBytes)
    $pgBytes  = New-Object byte[] 16; $rng.GetBytes($pgBytes)
    $kekB64 = [Convert]::ToBase64String($kekBytes)
    $jwtHex = ([BitConverter]::ToString($jwtBytes) -replace "-", "").ToLower()
    $pgHex  = ([BitConverter]::ToString($pgBytes) -replace "-", "").ToLower()

    @"
CALVIK_ENV=development
CALVIK_PG_PORT=55432
POSTGRES_USER=calvik
POSTGRES_PASSWORD=$pgHex
POSTGRES_DB=calvik
DATABASE_URL=postgres://calvik:${pgHex}@127.0.0.1:55432/calvik
REDIS_URL=redis://127.0.0.1:56379
NATS_URL=nats://127.0.0.1:54222
CALVIK_ACTIVE_KEK_ID=v1
CALVIK_KEKS=v1:$kekB64
CALVIK_JWT_SECRET=$jwtHex
LIVEKIT_API_KEY=devkey
LIVEKIT_API_SECRET=lk_$jwtHex
"@ | Set-Content -Path $EnvFile -Encoding UTF8
    Write-Host "[calvik-install] Generated secrets at $EnvFile"
}

$AssetUrl = "$CalvikRepo/releases/latest/download/calvik-windows-amd64.zip"
$SumUrl   = "$CalvikRepo/releases/latest/download/SHA256SUMS"
$TempDir  = Join-Path ([System.IO.Path]::GetTempPath()) ("calvik-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

try {
    $ZipPath = Join-Path $TempDir "calvik.zip"
    $SumPath = Join-Path $TempDir "SHA256SUMS"
    Write-Host "[calvik-install] Downloading Windows release & verifying SHA-256..."
    Invoke-WebRequest -Uri $AssetUrl -OutFile $ZipPath -UseBasicParsing
    Invoke-WebRequest -Uri $SumUrl -OutFile $SumPath -UseBasicParsing
    $ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
    $Sums = Get-Content $SumPath
    if (-not ($Sums | Where-Object { $_ -match $ActualHash })) {
        throw "SHA-256 checksum mismatch for calvik-windows-amd64.zip!"
    }
    Expand-Archive -Path $ZipPath -DestinationPath $BinDir -Force
} finally {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $TempDir
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$BinDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$BinDir", "User")
}

Write-Host "[calvik-install] Installed calvik.exe to $BinDir"
Write-Host "[calvik-install] Run 'calvik up && calvik doctor' in a new PowerShell window."
