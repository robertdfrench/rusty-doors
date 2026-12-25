#![cfg(target_os = "illumos")]

//! Use an ordinary test for local checks. Use `isolated` for process-wide
//! state, descriptor reuse checks, or callbacks that can abort the process.
//!
//! For a round trip, pass a raw procedure and client closure to `with_server`.
//! Use `with_setup` to configure the door yourself and call `serve(fd)`.
//! The client and server each re-run the test in a separate process.
//! Keep setup inside the closures and use one pair per test.

mod cases;
mod support;
