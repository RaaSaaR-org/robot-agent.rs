---
id: TASK-053
aliases:
- TASK-053
title: Phase 2 — measure Python sidecar baseline on Pi (gates rustypot swap)
slug: phase-2-measure-python-sidecar-baseline-on-pi-gates-rustypot-swap
status: todo
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- research
- benchmark
- hardware
sprint: ''
depends_on:
- "[[TASK-043]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---


# Phase 2 — measure Python sidecar baseline on Pi

## Why this exists

TASK-043 Phase 1 desk research recommended a tiny Rust replacement for
the five hot-path endpoints in `so101_sidecar.py`, backed by
`rustypot::Sts3215Controller`. **Provisional**, because the entire
case rests on two unmeasured hypotheses from the TASK-043 body:

- Python sidecar uses 5–10× more memory than a Rust equivalent
  (suspected 300–600 MB RSS — pulls in `torch`, `numpy`, `opencv`,
  `huggingface_hub`, `safetensors`)
- Per-call latency is 2–5× higher (suspected 5–15 ms p95 on
  `/state/fast`, vs < 2 ms for direct rustypot)

If neither holds — i.e. the Python sidecar is actually under 100 MB
RSS at idle and under 3 ms p95 — the swap saves nothing measurable
and TASK-054 should be cancelled instead of started.

This task is the measurement run that decides go/no-go.

## What to do

SSH `robot@192.168.178.45` with the SO-101 arm idle and connected.
The TS daemon + `so101_sidecar.py` should be running normally
through `neodem-so101.service`.

Run all five command blocks below and capture the raw output. Append
the results as a `## Results — Phase 2 (Pi baseline)` section to
`.mc/tasks/done/TASK-043-research-dora-rustypot-vs-lerobot.md` (the
task will have moved to done/ by the time this runs).

### 1. Memory baseline — three samples

```bash
sudo systemctl restart neodem-so101.service
sleep 5
echo "=== fresh start ==="
cat /proc/$(pgrep -f so101_sidecar)/status | grep -E '^Vm(RSS|Size|Data)'
sleep 60
echo "=== after 60s idle ==="
cat /proc/$(pgrep -f so101_sidecar)/status | grep -E '^Vm(RSS|Size|Data)'
for i in $(seq 1 100); do curl -s http://localhost:8765/state > /dev/null; done
echo "=== after 100 /state requests ==="
cat /proc/$(pgrep -f so101_sidecar)/status | grep -E '^Vm(RSS|Size|Data)'
```

### 2. Cold-start time

```bash
sudo systemctl restart neodem-so101.service
time bash -c 'until curl -sf http://localhost:8765/health >/dev/null; do sleep 0.05; done'
```

### 3. `/state/fast` latency, p50/p95/p99 over 1000 samples

```bash
for i in $(seq 1 1000); do
  curl -s -o /dev/null -w "%{time_total}\n" http://localhost:8765/state/fast
done | sort -n | awk '
  { t[NR]=$1 } END {
    print "n=" NR
    print "p50=" t[int(NR*0.50)]
    print "p95=" t[int(NR*0.95)]
    print "p99=" t[int(NR*0.99)]
    print "max=" t[NR]
  }'
```

### 4. `/action` latency

Build a small POST body for one joint and repeat 1000 times. Same
percentiles as step 3.

### 5. CPU under a 30 Hz polling loop for 60 s

```bash
pidstat -p $(pgrep -f so101_sidecar) 1 60 > /tmp/sidecar-cpu.log &
for i in $(seq 1 1800); do
  curl -s http://localhost:8765/state/fast > /dev/null
  sleep 0.033
done
wait
cat /tmp/sidecar-cpu.log
```

## Decision gate

After collecting the numbers, **one of three** must happen:

| Outcome | Action |
|---|---|
| RSS < 100 MB **and** p95 < 3 ms | Cancel TASK-054. Mark TASK-043 with a "## Decision — keep the Python sidecar" note. Close this task done. |
| RSS 100–300 MB **or** p95 3–10 ms | Borderline. Discuss before starting TASK-054 — the swap may not be worth the second binary to maintain. |
| RSS > 300 MB **or** p95 > 10 ms | Hypotheses confirmed. Promote TASK-054 from backlog to todo. |

## Acceptance criteria

- [ ] All five command blocks run on the Pi against the running sidecar
- [ ] Numbers appended to TASK-043 as `## Results — Phase 2 (Pi baseline)`
- [ ] Decision recorded — either cancel TASK-054, leave it borderline,
      or promote it to todo
- [ ] This task marked done

## Notes
%% mc-links: [[TASK-043]] %%

