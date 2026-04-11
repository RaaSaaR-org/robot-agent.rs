#!/usr/bin/env bash
# compare-rss.sh — sample RSS of the TS robot-agent (node) and the
# Rust robot-agent every minute and emit a CSV to stdout. Used by the
# A/B shadow soak in deploy/shadow-pi.md to confirm the Rust daemon
# stays below the TS daemon's memory baseline.
#
# Usage:
#   ./scripts/compare-rss.sh > ~/rss-shadow-$(date +%Y%m%d).csv &
#
# CSV columns: timestamp, ts_pid, ts_rss_kb, rs_pid, rs_rss_kb
#
# Both processes are matched by name. If you've renamed the Rust
# binary or run the TS daemon under pm2/systemd with a wrapper, edit
# the patterns below.

set -euo pipefail

TS_PATTERN="${TS_PATTERN:-node.*robot-agent}"
RS_PATTERN="${RS_PATTERN:-robot-agent$}"
INTERVAL="${INTERVAL:-60}"

echo "timestamp,ts_pid,ts_rss_kb,rs_pid,rs_rss_kb"

sample() {
    # ps -o pid,rss with no header. -C doesn't accept regex on Linux,
    # so use pgrep + ps in a loop. We grab the first match for each
    # daemon (the soak tests run a single instance of each).
    local pattern="$1"
    local pid
    pid=$(pgrep -f "$pattern" | head -n1 || true)
    if [ -z "$pid" ]; then
        echo ",,"
        return
    fi
    local rss
    rss=$(ps -o rss= -p "$pid" 2>/dev/null | tr -d ' ')
    echo "$pid,$rss"
}

while true; do
    ts_now=$(date -u +%Y-%m-%dT%H:%M:%SZ)
    ts_sample=$(sample "$TS_PATTERN")
    rs_sample=$(sample "$RS_PATTERN")
    echo "$ts_now,$ts_sample,$rs_sample"
    sleep "$INTERVAL"
done
