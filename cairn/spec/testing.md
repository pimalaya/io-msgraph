---
cairn: spec
capability: testing
status: current
---

# Testing

Where the tests live and which hosts run them.

### Requirement: Public-API tests live in tests/
A test going through the public API SHALL live in tests/, grouped by topic (client, coroutines, resources, logs, one file per projection, the live suite); src/ SHALL hold only the unit tests of private items. The scripted host answering each `HttpSend` with the next canned reply SHALL live in tests/scripted/mod.rs, the layer host in tests/common.rs, the fold helpers of the projection tests in tests/folding/mod.rs. No test SHALL widen the API.
