#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

# Warm up once, then take five measurements.
start_app 5
if ! wait_for_interactive; then
    stop_app
    echo "startup: app did not log interactive" >&2
    exit 1
fi
stop_app

values=()
for _ in 1 2 3 4 5; do
    start_app 5
    if ! wait_for_interactive; then
        stop_app
        echo "startup: app did not log interactive" >&2
        exit 1
    fi
    value="$(elapsed_ms)"
    if [ -z "$value" ]; then
        stop_app
        echo "startup: log line had no elapsed_ms" >&2
        exit 1
    fi
    values+=("$value")
    stop_app
done

sorted="$(printf '%s\n' "${values[@]}" | sort -n)"
min="$(printf '%s\n' "$sorted" | head -1)"
max="$(printf '%s\n' "$sorted" | tail -1)"
median="$(printf '%s\n' "$sorted" | median)"
echo "# startup min=${min} median=${median} max=${max} (ms)" >&2
emit startup_ms "$median" "$STARTUP_BUDGET_MS" "$(status_for "$median" "$STARTUP_BUDGET_MS")"
