#!/usr/bin/env sh
# Calvik One-Command Open-Source Installer (Linux & macOS)
# Usage: curl -fsSL https://calvik.dev/install.sh | sh
set -eu

CALVIK_HOME="${CALVIK_HOME:-$HOME/.calvik}"
CALVIK_REPO="${CALVIK_REPO:-https://github.com/Aokiro112/Calvik}"
CALVIK_VERSION="${CALVIK_VERSION:-latest}"
CHECK_ONLY="${CALVIK_CHECK_ONLY:-0}"

log() { printf "[calvik-install] %s\n" "$1"; }
fail() { printf "[calvik-install] ERROR: %s\n" "$1" >&2; exit 1; }

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
case "$OS" in
  linux|darwin) ;;
  *) fail "Unsupported OS '$OS'. On Windows, run: irm https://calvik.dev/install.ps1 | iex" ;;
esac
case "$ARCH" in
  x86_64|amd64) ARCH="amd64" ;;
  arm64|aarch64) ARCH="arm64" ;;
  *) fail "Unsupported architecture '$ARCH'." ;;
esac

log "Detected platform: ${OS}/${ARCH}"

command -v docker >/dev/null 2>&1 || fail "Docker is required. Install Docker Engine first: https://docs.docker.com/engine/install/"
docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 is required (`docker compose version`)."
if ! docker info >/dev/null 2>&1; then
  fail "Docker daemon is not running or current user lacks socket permissions."
fi
log "Verified Docker & Docker Compose v2."

mkdir -p "$CALVIK_HOME/bin" "$CALVIK_HOME/.calvik-data"

if [ "$CHECK_ONLY" = "1" ]; then
  log "CALVIK_CHECK_ONLY=1 verified preflight checks for ${OS}/${ARCH}; exiting before remote download."
  exit 0
fi

# Generate cryptographically random local .env if missing
if [ ! -f "$CALVIK_HOME/.env" ]; then
  KEK="$(head -c 32 /dev/urandom | base64 | tr -d '\n')"
  JWT="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  PG_PW="$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  LK_SEC="lk_$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  cat > "$CALVIK_HOME/.env" <<EOF
CALVIK_ENV=development
CALVIK_PG_PORT=55432
POSTGRES_USER=calvik
POSTGRES_PASSWORD=${PG_PW}
POSTGRES_DB=calvik
DATABASE_URL=postgres://calvik:${PG_PW}@127.0.0.1:55432/calvik
REDIS_URL=redis://127.0.0.1:56379
NATS_URL=nats://127.0.0.1:54222
CALVIK_ACTIVE_KEK_ID=v1
CALVIK_KEKS=v1:${KEK}
CALVIK_JWT_SECRET=${JWT}
LIVEKIT_API_KEY=devkey
LIVEKIT_API_SECRET=${LK_SEC}
EOF
  log "Generated secrets at $CALVIK_HOME/.env"
fi

# Check checksum-verified release download OR build from local cargo workspace if present
ASSET="calvik-${OS}-${ARCH}.tar.gz"
URL="${CALVIK_REPO}/releases/${CALVIK_VERSION}/download/${ASSET}"
SUM_URL="${CALVIK_REPO}/releases/${CALVIK_VERSION}/download/SHA256SUMS"

if command -v curl >/dev/null 2>&1 && curl -fsSLI "$URL" >/dev/null 2>&1; then
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  log "Downloading $ASSET + SHA256SUMS..."
  curl -fsSL "$URL" -o "$TMP_DIR/$ASSET"
  curl -fsSL "$SUM_URL" -o "$TMP_DIR/SHA256SUMS"
  (cd "$TMP_DIR" && sha256sum -c --ignore-missing SHA256SUMS) || fail "Checksum verification failed!"
  tar -xzf "$TMP_DIR/$ASSET" -C "$CALVIK_HOME/bin"
  chmod +x "$CALVIK_HOME/bin/calvik"
elif command -v cargo >/dev/null 2>&1 && [ -f "./Cargo.toml" ]; then
  log "Building calvik CLI directly from local repository workspace..."
  cargo build --release -p calvik-cli
  cp ./target/release/calvik "$CALVIK_HOME/bin/calvik"
else
  fail "Release binary unreachable and no local Cargo workspace found. Check ${CALVIK_REPO}/releases."
fi

log "Starting Calvik services..."
if [ -f "./docker-compose.yml" ]; then
  docker compose up -d postgres redis nats minio livekit
else
  (cd "$CALVIK_HOME" && "$CALVIK_HOME/bin/calvik" up)
fi

log "Calvik installed! Binary: $CALVIK_HOME/bin/calvik"
log "Run: calvik doctor"
