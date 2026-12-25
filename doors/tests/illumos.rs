#![cfg(target_os = "illumos")]

//! Use an ordinary test for local checks. Use `isolated` for process-wide
//! state, descriptor reuse checks, or callbacks that can abort the process.
//!
//! For a round trip, pass a raw procedure and client closure to `with_server`.
//! Use `with_setup` to configure the door yourself and call `serve(fd)`.
//! Each role runs the test from the beginning in its own process, so keep
//! setup inside the closures and use one scenario per test. For more peers
//! or explicit synchronization, see the forwarding and detach tests.

mod cases;
mod support;
