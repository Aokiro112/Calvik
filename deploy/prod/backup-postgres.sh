#!/usr/bin/env bash
set -euo pipefail

# Deterministic PostgreSQL backup script for Calvik production deployments.
# Usage: DATABASE_URL=postgres://... ./deploy/prod/backup-postgres.sh [output_dir]

OUT_DIR="${1:-./backups}"
mkdir -p "$OUT_DIR"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
OUT_FILE="${OUT_DIR}/calvik-pg-${STAMP}.dump"

if [ -z "${DATABASE_URL:-}" ]; then
  echo "ERROR: DATABASE_URL must be set." >&2
  exit 1
fi

if command -v pg_dump >/dev/null 2>&1; then
  pg_dump --format=custom --no-owner --no-privileges "$DATABASE_URL" --file="$OUT_FILE"
elif command -v docker >/dev/null 2>&1; then
  DOCKER_NET="${DOCKER_NETWORK:-host}"
  docker run --rm --network "$DOCKER_NET" postgres:16-alpine \
    pg_dump --format=custom --no-owner --no-privileges "$DATABASE_URL" > "$OUT_FILE"
else
  echo "ERROR: Neither pg_dump nor docker is available." >&2
  exit 1
fi

sha256sum "$OUT_FILE" > "${OUT_FILE}.sha256"
echo "Backup created: ${OUT_FILE} ($(wc -c < "$OUT_FILE") bytes)"
