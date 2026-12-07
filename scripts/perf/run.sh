#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

cd "$ROOT"
echo "Building release binary..." >&2
cargo build --release -p simrack-desktop >&2

results="$PERF_DIR/results.tsv"
report="$PERF_DIR/report.json"
: > "$results"

"$ROOT/scripts/perf/startup.sh" | tee -a "$results"
"$ROOT/scripts/perf/rss.sh" | tee -a "$results"
"$ROOT/scripts/perf/cpu.sh" | tee -a "$results"
"$ROOT/scripts/perf/size.sh" | tee -a "$results"

echo
printf '%-14s %10s %10s %6s\n' "METRIC" "VALUE" "BUDGET" "RESULT"
while IFS=$'\t' read -r metric value budget result; do
    [ -z "$metric" ] && continue
    printf '%-14s %10s %10s %6s\n' "$metric" "$value" "$budget" "$result"
done < "$results"

machine="$(sysctl -n hw.model 2>/dev/null || uname -m) macOS $(sw_vers -productVersion 2>/dev/null || echo unknown)"
{
    printf '{\n'
    printf '  "machine": "%s",\n' "$machine"
    printf '  "metrics": [\n'
    first=1
    while IFS=$'\t' read -r metric value budget result; do
        [ -z "$metric" ] && continue
        if [ "$first" -eq 1 ]; then
            first=0
        else
            printf ',\n'
        fi
        printf '    {"metric": "%s", "value": %s, "budget": %s, "result": "%s"}' \
            "$metric" "$value" "$budget" "$result"
    done < "$results"
    printf '\n  ]\n}\n'
} > "$report"

echo
echo "Report: $report"
if awk -F '\t' '$4 == "FAIL" { failed = 1 } END { exit !failed }' "$results"; then
    echo "PERF: FAIL"
    exit 1
fi
echo "PERF: PASS"
