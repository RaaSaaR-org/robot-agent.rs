---
id: TASK-011
aliases:
- TASK-011
title: 'handlers: task queue (push, list, cancel)'
slug: handlers-task-queue
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- rest
sprint: ''
depends_on:
- "[[TASK-010]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# handlers: task queue

## Description

In-memory FIFO task queue (max 5) plus three endpoints. Server pushes tasks; the daemon executes them sequentially via the command executor.

## Details

### Endpoints

- `POST /api/v1/robots/:id/tasks` — enqueue a `Task`. 503 if queue full.
- `GET /api/v1/robots/:id/tasks` — return current queue state (`TaskQueueState`).
- `DELETE /api/v1/robots/:id/tasks/:taskId` — cancel a queued task (or running, if it's the current one — best-effort).

### Current state (TS)

- `../robot-management-system/robot-agent/src/robot/TaskQueue.ts` — TS impl. Read for the FIFO + cancellation semantics.
- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — handler shapes
- Server caller: `../robot-management-system/server/src/services/TaskDistributor.ts:357`

### Rust implementation

- File: `crates/agent/src/api/tasks.rs`
- Queue type: `pub struct TaskQueue { items: VecDeque<Task>, max_size: usize, current: Option<Task> }` wrapped in `Arc<Mutex<>>` and held by `AppState`.
- Worker: spawn one tokio task at startup that loops: pop next task → execute via the command executor (TASK-010 logic) → mark done. Use a `tokio::sync::Notify` to wake the worker on enqueue.

### Files to create/modify

- `crates/agent/src/api/tasks.rs`
- `crates/agent/src/api/mod.rs`
- `crates/agent/src/state.rs` — add `task_queue: Arc<Mutex<TaskQueue>>` to `AppState`
- `crates/agent/src/main.rs` — spawn the worker

## Test Strategy

- `cargo test -p robot_agent` — enqueue 6 tasks, assert the 6th gets 503; enqueue 3, observe them processed in order; cancel the 2nd, observe it's skipped.
%% mc-links: [[TASK-010]] %%
