#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

measure_rss_mb() {
    local devices="$1"
    start_app "$devices"
    if ! wait_for_interactive; then
        stop_app
        echo "rss: app did not log interactive" >&2
        exit 1
    fi
    sleep 10
    local rss_kb
    rss_kb="$(ps -o rss= -p "$APP_PID" | tr -d ' ')"
    stop_app
    awk -v kb="$rss_kb" 'BEGIN { printf "%.1f", kb / 1024 }'
}

for devices in 5 20; do
    values=()
    for _ in 1 2 3 4 5; do
        values+=("$(measure_rss_mb "$devices")")
    done
    sorted="$(printf '%s\n' "${values[@]}" | sort -n)"
    min="$(printf '%s\n' "$sorted" | head -1)"
    max="$(printf '%s\n' "$sorted" | tail -1)"
    median="$(printf '%s\n' "$sorted" | median)"
    echo "# rss_${devices} min=${min} median=${median} max=${max} (MB, ps -o rss)" >&2

    if [ "$devices" -eq 5 ]; then
        emit rss_5_mb "$median" "$RSS_5_BUDGET_MB" "$(status_for "$median" "$RSS_5_BUDGET_MB")"
    else
        emit rss_20_mb "$median" "$RSS_20_BUDGET_MB" "$(status_for "$median" "$RSS_20_BUDGET_MB")"
    fi
done
