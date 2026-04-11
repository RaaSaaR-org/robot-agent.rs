//! Outbound HTTP clients for the two services the daemon talks to.
//!
//! - [`sidecar`] — `so101_sidecar.py` on port 8765 (arm I/O).
//! - [`vla_server`] — vla-server FastAPI on port 8000 (VLA inference).
//!   Added in TASK-049.
//!
//! Both follow the same shape: typed async methods built on `reqwest`,
//! private wire types that don't leak into the public REST surface, and
//! wiremock-backed unit tests.

pub mod sidecar;
