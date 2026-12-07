#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

start_app 5
if ! wait_for_interactive; then
    stop_app
    echo "cpu: app did not log interactive" >&2
    exit 1
fi

# Let startup work and the initial refresh settle, then sample idle CPU.
sleep 10
values=()
for _ in 1 2 3 4 5; do
    values+=("$(ps -o %cpu= -p "$APP_PID" | tr -d ' ')")
    sleep 2
done
stop_app

sorted="$(printf '%s\n' "${values[@]}" | sort -n)"
min="$(printf '%s\n' "$sorted" | head -1)"
max="$(printf '%s\n' "$sorted" | tail -1)"
median="$(printf '%s\n' "$sorted" | median)"
echo "# cpu min=${min} median=${median} max=${max} (%CPU, ps)" >&2
emit cpu_pct "$median" "$CPU_BUDGET_PCT" "$(status_for "$median" "$CPU_BUDGET_PCT")"
