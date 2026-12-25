#!/usr/bin/env bash
set -euo pipefail

# Verified PostgreSQL restore script for Calvik production deployments.
# Usage: DATABASE_URL=postgres://... ./deploy/prod/restore-postgres.sh <dump_file>

DUMP_FILE="${1:?Usage: restore-postgres.sh <dump_file>}"
if [ -z "${DATABASE_URL:-}" ]; then
  echo "ERROR: DATABASE_URL must be set." >&2
  exit 1
fi
if [ ! -f "$DUMP_FILE" ]; then
  echo "ERROR: Dump file not found: $DUMP_FILE" >&2
  exit 1
fi
if [ -f "${DUMP_FILE}.sha256" ]; then
  sha256sum -c "${DUMP_FILE}.sha256"
fi

if command -v pg_restore >/dev/null 2>&1; then
  pg_restore --clean --if-exists --no-owner --no-privileges --dbname="$DATABASE_URL" "$DUMP_FILE"
elif command -v docker >/dev/null 2>&1; then
  DOCKER_NET="${DOCKER_NETWORK:-host}"
  ABS_DUMP="$(realpath "$DUMP_FILE")"
  docker run --rm --network "$DOCKER_NET" -v "${ABS_DUMP}:/backup.dump:ro" postgres:16-alpine \
    pg_restore --clean --if-exists --no-owner --no-privileges --dbname="$DATABASE_URL" /backup.dump
else
  echo "ERROR: Neither pg_restore nor docker is available." >&2
  exit 1
fi

echo "Restore complete from ${DUMP_FILE}"
