# Rusty Doors
![](etc/social_media_preview.jpg)

The goal of this crate is to expose the [illumos][1] [Doors API][2] in
Rust. It exposes the native doors API verbatim, and also provides some
moderately safer abstractions.


## Tests
Run `watchparty make test` from the development host, or `make test`
directly on illumos. To run just the descriptor tests, use
`watchparty make test TEST_ARGS='--test headers cases::descriptors'`.
Run `make all` for the full build pipeline.

The [integration tests](doors/tests/cases) exercise the raw illumos
bindings. Each test keeps its server procedure and client assertions
together. The test executable runs a fresh copy of the selected test
for each process, so no separate example build is needed.


## Acknowledgements
* The social media preview image is due to [Jim Choate][4] under the
  terms of [CC BY-NC 2.0][5].
* This work preceeds, but was reignited by
  [oxidecomputer/rusty-doors][3].


<!-- REFERENCES -->
[1]: https://illumos.org/
[2]: https://github.com/robertdfrench/revolving-door
[3]: https://github.com/oxidecomputer/rusty-doors
[4]: https://www.flickr.com/photos/jimchoate/50854146398
[5]: https://creativecommons.org/licenses/by-nc/2.0/
