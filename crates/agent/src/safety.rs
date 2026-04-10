//! Safety heartbeat watchdog (server -> robot communication timeout).
//!
//! Distinct from `api/safety.rs`, which holds the HTTP handlers. This module
//! holds the background tokio task that triggers an e-stop if the server
//! heartbeat is stale (ISO 10218-1 communication timeout).
//!
//! Stub — populated by TASK-018. See `mc show TASK-018`.
