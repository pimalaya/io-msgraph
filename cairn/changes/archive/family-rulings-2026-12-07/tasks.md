---
cairn: tasks
change: family-rulings-2026-12-07
---

# Tasks

- [x] src/script.rs to tests/scripted/mod.rs, public-API tests to tests/, private-item tests kept in src/ (125 unit tests before, 16 after; 194 passing and 13 ignored before and after)
- [x] `MsgraphClientStdOptions` renamed `MsgraphClientOptions`, tests, README, AGENTS.md and spec followed
- [x] src/v1/client.rs split into client/error.rs, client/std.rs and client/connect.rs, the options and the std client behind `std`
- [x] Guard clean: module headers, import order, item order (src/v1/send.rs, src/v1/rest/batch.rs, src/v1/rest/users/events/ical.rs, tests/logs.rs)
- [x] Gates: tests, clippy, feature checks, docs, cairn verify, guard, fmt
