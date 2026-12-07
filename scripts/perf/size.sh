#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

bytes="$(stat -f%z "$BIN")"
mb="$(awk -v bytes="$bytes" 'BEGIN { printf "%.1f", bytes / 1048576 }')"
arch="$(uname -m)"
echo "# size arch=${arch} bytes=${bytes}" >&2
emit size_mb "$mb" "$SIZE_BUDGET_MB" "$(status_for "$mb" "$SIZE_BUDGET_MB")"
