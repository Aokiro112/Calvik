# Calvik Open-Source Installer (Windows PowerShell 5.1 / 7+)
# Live GitHub:  irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex
# Custom Domain: irm https://calvik.dev/install.ps1 | iex
$ErrorActionPreference = "Stop"

$CalvikHome = if ($env:CALVIK_HOME) { $env:CALVIK_HOME } else { Join-Path $env:USERPROFILE ".calvik" }
$CalvikRepo = if ($env:CALVIK_REPO) { $env:CALVIK_REPO } else { "https://github.com/Aokiro112/Calvik" }
$BinDir     = Join-Path $CalvikHome "bin"

Write-Host "`nCalvik Windows Installer ($CalvikRepo)`n" -ForegroundColor Cyan

if (-not [Environment]::Is64BitOperatingSystem) {
    throw "Calvik requires 64-bit Windows."
}
Write-Host "  [ok] Platform: windows/amd64" -ForegroundColor Green

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    throw "Docker Desktop (with WSL2 backend) is required. Install via: winget install -e --id Docker.DockerDesktop"
}
docker compose version | Out-Null
Write-Host "  [ok] Docker & Docker Compose v2 verified" -ForegroundColor Green

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
foreach ($sub in @("postgres", "redis", "nats", "minio")) {
    New-Item -ItemType Directory -Force -Path (Join-Path $CalvikHome ".calvik-data\$sub") | Out-Null
}

$EnvFile = Join-Path $CalvikHome ".env"
if (-not (Test-Path $EnvFile)) {
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    $kekBytes = New-Object byte[] 32; $rng.GetBytes($kekBytes)
    $jwtBytes = New-Object byte[] 32; $rng.GetBytes($jwtBytes)
    $pgBytes  = New-Object byte[] 16; $rng.GetBytes($pgBytes)
    $s3Bytes  = New-Object byte[] 16; $rng.GetBytes($s3Bytes)
    $lkBytes  = New-Object byte[] 8;  $rng.GetBytes($lkBytes)
    $kekB64 = [Convert]::ToBase64String($kekBytes)
    $jwtHex = ([BitConverter]::ToString($jwtBytes) -replace "-", "").ToLower()
    $pgHex  = ([BitConverter]::ToString($pgBytes) -replace "-", "").ToLower()
    $s3Hex  = ([BitConverter]::ToString($s3Bytes) -replace "-", "").ToLower()
    $lkHex  = ([BitConverter]::ToString($lkBytes) -replace "-", "").ToLower()

    @"
CALVIK_ENV=development
CALVIK_HTTP_PORT=8080
CALVIK_CONSOLE_PORT=3002
CALVIK_PG_PORT=55432
CALVIK_REDIS_PORT=56379
CALVIK_NATS_PORT=54222
CALVIK_NATS_MON_PORT=58222
CALVIK_MINIO_PORT=59000
CALVIK_MINIO_CONSOLE_PORT=59001
CALVIK_LIVEKIT_PORT=57880
POSTGRES_USER=calvik
POSTGRES_PASSWORD=$pgHex
POSTGRES_DB=calvik
DATABASE_URL=postgres://calvik:${pgHex}@127.0.0.1:55432/calvik
REDIS_URL=redis://127.0.0.1:56379
NATS_URL=nats://127.0.0.1:54222
S3_ENDPOINT=http://127.0.0.1:59000
S3_BUCKET=calvik-recordings
S3_ACCESS_KEY=ck_s3_$lkHex
S3_SECRET_KEY=$s3Hex
LIVEKIT_URL=ws://127.0.0.1:57880
LIVEKIT_API_KEY=lk_key_$lkHex
LIVEKIT_API_SECRET=lk_$jwtHex
CALVIK_ACTIVE_KEK_ID=v1
CALVIK_KEKS=v1:$kekB64
CALVIK_JWT_SECRET=$jwtHex
CALVIK_ALLOW_PRIVATE_WEBHOOKS=false
"@ | Set-Content -Path $EnvFile -Encoding UTF8
    Write-Host "  [ok] Generated cryptographic keys at $EnvFile" -ForegroundColor Green
}

# Download repository manifests cleanly into $CalvikHome
$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("calvik-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

try {
    $SrcZip = Join-Path $TempDir "calvik-main.zip"
    Invoke-WebRequest -Uri "$CalvikRepo/archive/refs/heads/main.zip" -OutFile $SrcZip -UseBasicParsing
    $ExtractDir = Join-Path $TempDir "src"
    Expand-Archive -Path $SrcZip -DestinationPath $ExtractDir -Force
    $RootSub = Get-ChildItem -Path $ExtractDir -Directory | Select-Object -First 1
    Get-ChildItem -Path $RootSub.FullName -Force | ForEach-Object {
        Copy-Item -Path $_.FullName -Destination (Join-Path $CalvikHome $_.Name) -Recurse -Force
    }

    # Try downloading prebuilt checksum-verified release binary; fall back to local Cargo or PowerShell Docker launcher
    $AssetUrl = "$CalvikRepo/releases/latest/download/calvik-windows-amd64.zip"
    $SumUrl   = "$CalvikRepo/releases/latest/download/SHA256SUMS"
    $Downloaded = $false
    try {
        $ZipPath = Join-Path $TempDir "calvik.zip"
        $SumPath = Join-Path $TempDir "SHA256SUMS"
        Invoke-WebRequest -Uri $AssetUrl -OutFile $ZipPath -UseBasicParsing
        Invoke-WebRequest -Uri $SumUrl -OutFile $SumPath -UseBasicParsing
        $ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
        $Sums = Get-Content $SumPath
        if (-not ($Sums | Where-Object { $_ -match $ActualHash })) {
            throw "SHA-256 checksum mismatch for calvik-windows-amd64.zip!"
        }
        Expand-Archive -Path $ZipPath -DestinationPath $BinDir -Force
        $Downloaded = $true
        Write-Host "  [ok] Installed verified calvik.exe" -ForegroundColor Green
    } catch {
        Write-Host "  [info] No prebuilt Windows release yet; installing PowerShell CLI wrapper" -ForegroundColor DarkGray
    }

    if (-not $Downloaded) {
        @"
@echo off
setlocal
set "HOME_DIR=$CalvikHome"
if "%~1"=="up" (
  if "%~2"=="--full" (
    docker compose --project-directory "%HOME_DIR%" -f "%HOME_DIR%\docker-compose.yml" --env-file "%HOME_DIR%\.env" --profile full up -d
  ) else (
    docker compose --project-directory "%HOME_DIR%" -f "%HOME_DIR%\docker-compose.yml" --env-file "%HOME_DIR%\.env" up -d postgres redis nats minio livekit
  )
) else if "%~1"=="status" (
  docker compose --project-directory "%HOME_DIR%" -f "%HOME_DIR%\docker-compose.yml" --env-file "%HOME_DIR%\.env" ps
) else if "%~1"=="doctor" (
  docker compose --project-directory "%HOME_DIR%" -f "%HOME_DIR%\docker-compose.yml" --env-file "%HOME_DIR%\.env" ps
  curl -fsS http://127.0.0.1:8080/readyz
) else if "%~1"=="uninstall" (
  docker compose --project-directory "%HOME_DIR%" -f "%HOME_DIR%\docker-compose.yml" --env-file "%HOME_DIR%\.env" down
) else (
  docker compose --project-directory "%HOME_DIR%" -f "%HOME_DIR%\docker-compose.yml" --env-file "%HOME_DIR%\.env" %*
)
"@ | Set-Content -Path (Join-Path $BinDir "calvik.cmd") -Encoding ASCII
    }
} finally {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $TempDir
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$BinDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$BinDir", "User")
    Write-Host "  [ok] Added $BinDir to User PATH" -ForegroundColor Green
}

Push-Location $CalvikHome
try {
    docker compose up -d postgres redis nats minio livekit
} finally {
    Pop-Location
}

Write-Host "`nCalvik installed and infrastructure started!" -ForegroundColor Green
Write-Host "  Install dir : $CalvikHome"
Write-Host "  Start full  : Open a new PowerShell window and run 'calvik up --full'"
Write-Host "  Verify      : calvik doctor`n"
