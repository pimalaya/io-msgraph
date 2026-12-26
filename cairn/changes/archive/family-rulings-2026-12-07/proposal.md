---
cairn: change
id: family-rulings-2026-12-07
status: landed
created: 2026-12-07
---

# The family rulings of 2026-12-07

## Why

The owner's review of io-smtp on 2026-12-07 ruled on points that reach the whole family (io-free cairn/changes/family-migration, section "Owner rulings, 2026-12-07 (io-smtp review)"), io-smtp being the reference. Four apply here: the tests through the public API leave src/ (ruling 1), the options holding pimalaya-stream's `Tls` and `Proxy` lose `Std` (ruling 2), a client.rs mixing concerns splits (ruling 3), and the guard script of the layout rules passes (ruling 6, the brief's 5).

## What

- Tests: src/script.rs moves to tests/scripted/mod.rs; every test going through the public API moves to tests/ (tests/client.rs, tests/resources.rs, tests/events_ical.rs, tests/todo_ical.rs, tests/contacts_vcard.rs, the exchange tests into tests/coroutines.rs), the fold helpers copied to tests/folding/mod.rs. src/ keeps the unit tests of private items only: the stash lines, `Boundary` and `recurrence`, `strip_html`, the Windows zone table.
- Naming: `MsgraphClientStdOptions` becomes `MsgraphClientOptions`.
- Client split: src/v1/client.rs keeps the trait macro and `IO`; `MsgraphClientError` moves to client/error.rs, `MsgraphClientStd` to client/std.rs, `MsgraphClientOptions` to client/connect.rs, both behind `std`. No re-export: the paths are `client::error::MsgraphClientError`, `client::connect::MsgraphClientOptions`, `client::std::MsgraphClientStd`.
- Layout: every module opens with `//! # Title`, imports follow GUIDELINES crate-004 (no `super::`, one `use` per crate per block), items crate-010 (consts first, the file's error next, inherent impls under their type); `bash .github/scripts/check-rust-layout.sh` passes.

## Choices

- client/connect.rs holds no `prepare`: Graph's client has no connect to prepare, its connections opening at each request inside io-http's layer, so the runtime-free part is the options alone. The file keeps io-smtp's name, as io-jmap and io-gmail do.
- client/connect.rs sits behind `std`, with no `connect` feature of its own, as in io-jmap and io-gmail: io-http gates `HTTP_READ_TIMEOUT`, the options' default, on its `net` until its own split, and the family dropped crate-owned read timeouts for io-http's on 2026-12-06. With no async client, options without the std client serve nothing; widening the gate once io-http frees the constant breaks nobody.
- The `std` client keeps `default_alpn`: dropping it is not among the rulings applied here.
