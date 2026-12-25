# Examples

The `barebones_*`, `procmac_*`, and `capitalize_door_response_server`
programs demonstrate different ways to implement door servers. See each
program's `main` function for its attachment path and lifetime.

For complete client and server interactions using the raw bindings, see
the [integration tests](../tests/cases). Run them from the development
host with `watchparty make test TEST_ARGS='--test headers'`.
