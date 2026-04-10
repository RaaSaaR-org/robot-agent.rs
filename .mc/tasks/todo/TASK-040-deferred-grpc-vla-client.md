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
