#!/usr/bin/env bash
# Calvik Open-Source Installer (Linux & macOS)
# Live GitHub:  curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash
# Custom Domain: curl -fsSL https://calvik.dev/install | bash
set -euo pipefail

CALVIK_REPO="${CALVIK_REPO:-https://github.com/Aokiro112/Calvik}"
CALVIK_HOME="${CALVIK_HOME:-$HOME/.calvik}"
CALVIK_BIN_DIR="${CALVIK_BIN_DIR:-$CALVIK_HOME/bin}"
CALVIK_VERSION="${CALVIK_VERSION:-latest}"
MODIFY_PATH=1
CHECK_ONLY="${CALVIK_CHECK_ONLY:-0}"
START_STACK=1

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version) CALVIK_VERSION="${2:?missing version}"; shift 2 ;;
    --dir) CALVIK_HOME="${2:?missing dir}"; CALVIK_BIN_DIR="$CALVIK_HOME/bin"; shift 2 ;;
    --no-modify-path) MODIFY_PATH=0; shift ;;
    --no-start) START_STACK=0; shift ;;
    --check-only) CHECK_ONLY=1; shift ;;
    -h|--help)
      cat <<'HELP'
Calvik Open-Source Installer
Usage:
  curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash
  curl -fsSL https://calvik.dev/install | bash -s -- [options]

Options:
  --version <tag>     Install a specific release tag (default: latest)
  --dir <path>        Install directory (default: ~/.calvik)
  --no-modify-path    Do not edit shell profile files
  --no-start          Download and configure without starting containers
  --check-only        Verify OS, arch, and Docker prerequisites then exit
HELP
      exit 0 ;;
    *) printf "\033[31m[calvik]\033[0m Unknown option: %s\n" "$1" >&2; exit 1 ;;
  esac
done

BOLD="\033[1m"; ACCENT="\033[38;5;167m"; GREEN="\033[32m"; DIM="\033[2m"; RESET="\033[0m"
if [ ! -t 1 ]; then BOLD=""; ACCENT=""; GREEN=""; DIM=""; RESET=""; fi

step() { printf "${ACCENT}==>${RESET} ${BOLD}%s${RESET}\n" "$1"; }
ok()   { printf "  ${GREEN}✓${RESET} %s\n" "$1"; }
info() { printf "  ${DIM}%s${RESET}\n" "$1"; }
fail() { printf "\033[31m[calvik] ERROR:\033[0m %s\n" "$1" >&2; exit 1; }

printf "\n${BOLD}Calvik Installer${RESET} ${DIM}(%s)${RESET}\n\n" "$CALVIK_REPO"

# 1. OS & Arch detection
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
case "$OS" in
  linux|darwin) ;;
  *) fail "Unsupported OS '$OS'. On Windows PowerShell run: irm ${CALVIK_REPO}/raw/main/install/install.ps1 | iex" ;;
esac
case "$ARCH" in
  x86_64|amd64) ARCH="amd64" ;;
  arm64|aarch64) ARCH="arm64" ;;
  *) fail "Unsupported architecture '$ARCH'." ;;
esac
step "Platform: ${OS}/${ARCH}"

# 2. Prerequisite checks
command -v curl >/dev/null 2>&1 || fail "curl is required."
command -v tar  >/dev/null 2>&1 || fail "tar is required."
command -v docker >/dev/null 2>&1 || fail "Docker is required. Install: https://docs.docker.com/engine/install/"
docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 is required ('docker compose version')."
docker info >/dev/null 2>&1 || fail "Docker daemon is not running or lacks permissions."
ok "Docker Engine & Compose v2 ready"

if [ "$CHECK_ONLY" = "1" ]; then
  ok "Preflight check passed (--check-only)."
  exit 0
fi

# 3. Directory & cryptographic .env setup
mkdir -p "$CALVIK_HOME" "$CALVIK_BIN_DIR" "$CALVIK_HOME/.calvik-data/postgres" "$CALVIK_HOME/.calvik-data/redis" "$CALVIK_HOME/.calvik-data/nats" "$CALVIK_HOME/.calvik-data/minio"

if [ ! -f "$CALVIK_HOME/.env" ]; then
  KEK="$(head -c 32 /dev/urandom | base64 | tr -d '\n')"
  JWT="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  PG_PW="$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  S3_AK="ck_s3_$(head -c 8 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  S3_SK="$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  LK_AK="lk_key_$(head -c 8 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  LK_SEC="lk_$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  cat > "$CALVIK_HOME/.env" <<EOF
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
POSTGRES_PASSWORD=${PG_PW}
POSTGRES_DB=calvik
DATABASE_URL=postgres://calvik:${PG_PW}@127.0.0.1:55432/calvik
REDIS_URL=redis://127.0.0.1:56379
NATS_URL=nats://127.0.0.1:54222
S3_ENDPOINT=http://127.0.0.1:59000
S3_BUCKET=calvik-recordings
S3_ACCESS_KEY=${S3_AK}
S3_SECRET_KEY=${S3_SK}
LIVEKIT_URL=ws://127.0.0.1:57880
LIVEKIT_API_KEY=${LK_AK}
LIVEKIT_API_SECRET=${LK_SEC}
CALVIK_ACTIVE_KEK_ID=v1
CALVIK_KEKS=v1:${KEK}
CALVIK_JWT_SECRET=${JWT}
CALVIK_ALLOW_PRIVATE_WEBHOOKS=false
EOF
  ok "Generated cryptographic keys at $CALVIK_HOME/.env"
else
  info "Keeping existing $CALVIK_HOME/.env"
fi

# 4. Fetch repository runtime files (docker-compose.yml, deploy/) into CALVIK_HOME
step "Installing Calvik runtime & CLI into $CALVIK_HOME"
if [ -f "./Cargo.toml" ] && [ -f "./docker-compose.yml" ]; then
  cp -f ./docker-compose.yml "$CALVIK_HOME/docker-compose.yml"
  cp -rf ./deploy "$CALVIK_HOME/"
  SRC_DIR="$(pwd)"
else
  TMP_SRC="$(mktemp -d)"
  trap 'rm -rf "$TMP_SRC"' EXIT
  TARBALL_URL="${CALVIK_REPO}/archive/refs/heads/main.tar.gz"
  info "Downloading $TARBALL_URL"
  curl -fsSL "$TARBALL_URL" -o "$TMP_SRC/calvik.tar.gz"
  tar -xzf "$TMP_SRC/calvik.tar.gz" --strip-components=1 -C "$CALVIK_HOME"
  SRC_DIR="$CALVIK_HOME"
fi
ok "Workspace & Compose manifests ready"

# 5. Install `calvik` CLI binary (Release tarball+SHA256 -> local Cargo build -> Compose shim fallback)
ASSET="calvik-${OS}-${ARCH}.tar.gz"
REL_BASE="${CALVIK_REPO}/releases"
[ "$CALVIK_VERSION" = "latest" ] && REL_URL="${REL_BASE}/latest/download" || REL_URL="${REL_BASE}/download/${CALVIK_VERSION}"

if curl -fsSLI "${REL_URL}/${ASSET}" >/dev/null 2>&1; then
  TMP_BIN="$(mktemp -d)"
  curl -fsSL "${REL_URL}/${ASSET}" -o "$TMP_BIN/$ASSET"
  curl -fsSL "${REL_URL}/SHA256SUMS" -o "$TMP_BIN/SHA256SUMS"
  (cd "$TMP_BIN" && (sha256sum -c --ignore-missing SHA256SUMS || shasum -a 256 -c SHA256SUMS))
  tar -xzf "$TMP_BIN/$ASSET" -C "$CALVIK_BIN_DIR"
  chmod +x "$CALVIK_BIN_DIR/calvik"
  rm -rf "$TMP_BIN"
  ok "Installed verified prebuilt binary to $CALVIK_BIN_DIR/calvik"
elif command -v cargo >/dev/null 2>&1 && [ -f "$SRC_DIR/Cargo.toml" ]; then
  info "No release tarball published yet for ${CALVIK_VERSION}; building calvik-cli locally via Cargo..."
  (cd "$SRC_DIR" && cargo build --release -p calvik-cli)
  cp -f "$SRC_DIR/target/release/calvik" "$CALVIK_BIN_DIR/calvik"
  chmod +x "$CALVIK_BIN_DIR/calvik"
  ok "Built & installed $CALVIK_BIN_DIR/calvik"
else
  # Pure-Docker POSIX CLI wrapper when neither release binary nor local Rust toolchain exists
  cat > "$CALVIK_BIN_DIR/calvik" <<EOF
#!/usr/bin/env sh
set -eu
HOME_DIR="$CALVIK_HOME"
HTTP_PORT="\${CALVIK_HTTP_PORT:-8080}"
if [ -f "\$HOME_DIR/.env" ]; then
  ENV_PORT="\$(grep -E '^CALVIK_HTTP_PORT=' "\$HOME_DIR/.env" | head -n1 | cut -d= -f2- || true)"
  [ -n "\$ENV_PORT" ] && HTTP_PORT="\$ENV_PORT"
fi
COMPOSE="docker compose --project-directory \$HOME_DIR -f \$HOME_DIR/docker-compose.yml --env-file \$HOME_DIR/.env"
case "\${1:-help}" in
  up)
    shift
    if [ "\${1:-}" = "--full" ]; then
      shift
      exec \$COMPOSE --profile full up -d "\$@"
    fi
    exec \$COMPOSE up -d postgres redis nats minio livekit "\$@"
    ;;
  down) shift; exec \$COMPOSE down "\$@" ;;
  status) exec \$COMPOSE ps ;;
  logs) shift; exec \$COMPOSE logs -f --tail 100 "\$@" ;;
  doctor) \$COMPOSE ps && curl -fsS "http://127.0.0.1:\${HTTP_PORT}/readyz" || true ;;
  uninstall) exec \$COMPOSE down "\${2:-}" ;;
  *) echo "Calvik CLI wrapper (\$HOME_DIR). Usage: calvik {up [--full]|down|status|logs|doctor|uninstall}" ;;
esac
EOF
  chmod +x "$CALVIK_BIN_DIR/calvik"
  ok "Installed Docker CLI wrapper at $CALVIK_BIN_DIR/calvik"
fi

# 6. Add CALVIK_BIN_DIR to PATH automatically (OpenCode-style)
if [ "$MODIFY_PATH" = "1" ]; then
  PATH_LINE="export PATH=\"$CALVIK_BIN_DIR:\$PATH\""
  for rc in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do
    if [ -f "$rc" ] && ! grep -q "$CALVIK_BIN_DIR" "$rc" 2>/dev/null; then
      printf "\n# Calvik CLI\n%s\n" "$PATH_LINE" >> "$rc"
    fi
  done
  ok "Added $CALVIK_BIN_DIR to PATH"
fi

# 7. Boot infrastructure containers
if [ "$START_STACK" = "1" ]; then
  step "Starting Calvik services (Postgres, Redis, NATS, SeaweedFS S3, LiveKit)"
  (cd "$CALVIK_HOME" && docker compose up -d postgres redis nats minio livekit)
  ok "Infrastructure containers are running"
fi

printf "\n${BOLD}${GREEN}Calvik installed successfully!${RESET}\n"
printf "  Install dir : %s\n" "$CALVIK_HOME"
printf "  CLI binary  : %s\n" "$CALVIK_BIN_DIR/calvik"
printf "  Start full  : export PATH=\"%s:\$PATH\" && calvik up --full\n" "$CALVIK_BIN_DIR"
printf "  Verify      : calvik doctor\n\n"
