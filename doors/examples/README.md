# Examples

The raw API examples are independent programs used by the integration
tests in `doors/tests/illumos.rs`. Each server and client has its own
source file. For example, `credentials_server.rs` obtains the caller's
credentials, and `credentials_client.rs` checks them against its own.
The descriptor forwarding test launches a source server, a broker
server, and two clients.

`Scenario` launches these executables, waits for each server's `READY`
message, and checks each program's exit status. It captures output for
failure reports, enforces timeouts, and cleans up processes and temporary
files. Run `make test` on illumos, or `watchparty make test` from the
development host, to build the examples and run the suite.

## Running a server and client

On illumos, create a directory for the door's attachment path and start
the echo server:

```sh
mkdir -p /tmp/doors-examples
cargo run --example echo_server -- /tmp/doors-examples echo
```

After it prints `READY`, run the client in another terminal:

```sh
cargo run --example echo_client -- /tmp/doors-examples echo
```

The paired examples take a directory and endpoint name. The server
attaches its door at `DIRECTORY/ENDPOINT.door`. Type `stop` into the
server's terminal to detach and revoke it. Servers also accept `detach`
and `attach` commands for the attachment lifecycle tests.

Examples such as `door_bind.rs`, `door_info.rs`, and `door_unref.rs`
exercise an API within one process and can run without arguments:

```sh
cargo run --example door_bind
```

The attachment examples take the same directory and endpoint arguments
as the paired examples. Common argument parsing, attachment management,
and call helpers live in `support/mod.rs`; the thread creation examples
share callbacks in `support/threads.rs`.

The `barebones_*`, `procmac_*`, and
`capitalize_door_response_server.rs` examples demonstrate the other
crate interfaces and keep their existing command-line interfaces.
