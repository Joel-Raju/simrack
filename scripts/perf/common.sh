#!/usr/bin/env bash
# Shared helpers for the SimRack performance scripts.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="$ROOT/target/release/simrack-desktop"
PERF_DIR="$ROOT/target/perf"
LOG_DIR="$PERF_DIR/logs"

STARTUP_BUDGET_MS=700
RSS_5_BUDGET_MB=150
RSS_20_BUDGET_MB=200
CPU_BUDGET_PCT=1.0
SIZE_BUDGET_MB=25

mkdir -p "$PERF_DIR" "$LOG_DIR"

APP_PID=""

start_app() {
    local devices="$1"
    rm -f "$LOG_DIR"/simrack.log*
    SIMRACK_FAKE=1 SIMRACK_FAKE_DEVICES="$devices" SIMRACK_LOG_DIR="$LOG_DIR" \
        "$BIN" >/dev/null 2>&1 &
    APP_PID=$!
    # Avoid bash 3.2's "Terminated" job-control chatter when we kill it.
    disown "$APP_PID" 2>/dev/null || true
}

wait_for_interactive() {
    local attempts=0
    while [ "$attempts" -lt 100 ]; do
        if grep -q "interactive" "$LOG_DIR"/simrack.log* 2>/dev/null; then
            return 0
        fi
        if ! kill -0 "$APP_PID" 2>/dev/null; then
            return 1
        fi
        sleep 0.1
        attempts=$((attempts + 1))
    done
    return 1
}

stop_app() {
    if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then
        kill -TERM "$APP_PID" 2>/dev/null || true
        local attempts=0
        while kill -0 "$APP_PID" 2>/dev/null && [ "$attempts" -lt 20 ]; do
            sleep 0.1
            attempts=$((attempts + 1))
        done
        if kill -0 "$APP_PID" 2>/dev/null; then
            kill -KILL "$APP_PID" 2>/dev/null || true
        fi
    fi
    APP_PID=""
}

elapsed_ms() {
    grep -ho 'elapsed_ms=[0-9]*' "$LOG_DIR"/simrack.log* 2>/dev/null \
        | tail -1 \
        | cut -d= -f2
}

median() {
    sort -n | awk '{ values[NR] = $1 } END { print values[int((NR + 1) / 2)] }'
}

status_for() {
    awk -v value="$1" -v budget="$2" 'BEGIN { exit !(value < budget) }' && echo PASS || echo FAIL
}

emit() {
    printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4"
}
