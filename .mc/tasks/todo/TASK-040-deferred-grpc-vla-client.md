---
id: TASK-040
aliases:
- TASK-040
title: 'deferred: gRPC VLA client (tonic + prost)'
slug: deferred-grpc-vla-client
status: backlog
priority: 4
owner: ''
projects: []
customers: []
tags:
- deferred
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# deferred: gRPC VLA client

## Why deferred

The VLA call path on the Pi today is: daemon → sidecar (HTTP) → `vla_runner.py` → vla-server (HTTP). gRPC is not on the wire anywhere. The `protos/vla_inference.proto` exists but is unused. TASK-152 mentions a future Tier-2 gRPC port worth 5–10× speedup on serialization, but that math only matters if image encoding becomes a bottleneck — and inference time (200–500ms) currently dominates by 50–100×.

## If we ever do this

- Crates: `tonic`, `prost`, `prost-build`
- Source: `../robot-management-system/protos/vla_inference.proto`
- Need vla-server to also speak gRPC (it's currently HTTP/FastAPI only)

## Reactivation criteria

- Image encoding becomes a measurable bottleneck (`> 50ms per inference step`)
- Or vla-server adds a gRPC interface and HTTP gets deprecated

## Alternative runtime to consider: dora-rs

If we ever pull the VLA inference loop in-process (instead of proxying HTTP), [dora-rs](https://dora-rs.ai/) is the candidate runtime. Reasons:

- Apache Arrow shared-memory transport gives zero-copy frame routing from camera → VLA node → control node on the same host (10–17× lower latency than ROS2 in their benchmarks)
- Python and Rust nodes interop natively, so the existing `vla_runner.py` could become a dora Python node without a rewrite
- Hugging Face LeRobot already uses dora for demo pipelines, so there is prior art for the VLA-on-dora pattern

What dora does NOT solve and why it stays deferred:

- No REST/service model — the daemon's HTTP surface (`:41243`) and `roboctl` request/reply path have no analog in dora; we'd run dora alongside, not instead of, the current architecture
- Three-process deployment (`coordinator` + `daemon` + dataflow) complicates the Pi systemd story (TASK-029/030)
- Distributed mode is flagged `_unstable_deploy`
- No SO-101 driver in node-hub — we'd still write hardware glue ourselves

Reactivation criterion (dora-specific): we decide to run the VLA model in-process on the Pi *and* the camera→inference→actuation loop becomes the dominant latency budget. Until then dora is a solution to problems we don't have. See also [[TASK-043]] (dora-rs / rustypot vs lerobot sidecar benchmark) for the upstream evaluation.
