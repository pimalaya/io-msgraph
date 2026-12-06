---
cairn: tasks
change: coroutine-v2
---

# Tasks

## A. Read and snapshot

- [x] Read io-free's cairn/spec and core, io-http's coroutine.rs, layer.rs, client.rs and change notes, io-jmap's port (send.rs, script.rs, client.rs, its change), io-imap's lessons; io-msgraph's cairn/spec and src/
- [x] Snapshot master: 186 tests listed (110 unit, 62 in tests/coroutines.rs, 13 live and ignored in tests/msgraph.rs, 1 doc), clippy clean; CI runs pimalaya/nix's shared tests workflow and the live job

## B. Core

- [x] src/v1/send.rs: `MsgraphRequest`, `msgraph_send`, `msgraph_send_bytes` over one private exchange; redirects as `UnexpectedRedirect(Url)`; `MsgraphUrlLog`; `MsgraphSendError` on thiserror, its `Debug` redacting the redirect URL; `keep_alive` gone
- [x] src/v1/page.rs: `msgraph_page_get`; src/v1/rest/batch.rs: `msgraph_batch`, one `HttpSend`, `Retry-After` parsing as master
- [x] src/script.rs: the scripted `HttpSend` host of the unit tests

## C. The operation folders

- [x] users (get, send_mail), mail_folders, messages (attachments included), contact_folders, contacts, calendars, events, todo lists and tasks: 79 functions. The single-constructor coroutines were rewritten by a script from master's shape (struct, `new`, `resume`), the paged ones and the two `$value` downloads by hand; every file read back after

## D. Client, tests, docs

- [x] `MsgraphClient`/`MsgraphClientAsync` written once by `msgraph_client_methods!`, `send` and `page_get` by hand (generic); `MsgraphClientStd` over io-http's `HttpClientStd`; `MsgraphClientError` with `http_send_error`
- [x] TLS features, `vendored`, anyhow and the `Tls` re-export removed; io-free, io-http and pimalaya-stream by git pins on `coroutine-v2`
- [x] tests/common.rs: `run` drives a coroutine inside io-http's real layer over canned bytes (master's byte-level assertions kept), `refused` checks a coroutine asks nothing
- [x] Every test of master kept under its name (below); tests for the new risks added (below)
- [x] lib.rs header and its example (a host answering `HttpSend`), README, AGENTS.md, CHANGELOG, the live job's features in .github/workflows/tests.yml

## E. Fresh review fixes (2026-12-06)

- [x] `MsgraphSendError::http_send_error` and `MsgraphClientError::http_send_error` give `None` for a request refused before any byte of it was sent (io-http's new `HttpSendError::is_refused`), as io-jmap and io-gmail do: the review saw `Send(Send(UrlUnsupportedScheme("ftp")))` giving `Some`. Test first: `http_send_error_is_none_for_a_refusal` (tests/coroutines.rs, an `ftp://` URL and a `GE T` method through io-http's real layer), seen failing on the code before
- [x] No link logged with its query: `MsgraphPage`, `MsgraphBatchRequest` and `MsgraphBatchResponse` have a hand-written `Debug` showing their links through `MsgraphUrlLog` (which gains a quoted `Debug`), so `trace!("out: {out:?}")`, batch.rs's `trace!("requests: {requests:?}")` and a caller's `Debug` keep the tokens out. Test first: tests/logs.rs `no_record_holds_the_token_of_a_link_graph_answered` (a page answering both links, a batch request URL and an inner page body, each with a token; and the caller's `Debug` of the output), seen failing on the code before, the reviewer's probe in its first half
- [x] `msgraph_messages_delta` takes `max_page_size: Option<u32>` last, as every function whose master coroutine had the builder (the proposal, delta and CHANGELOG already said so); the client's `messages_delta` passes `None`, as master's did. Test: `messages_delta_takes_the_page_size_last` (tests/coroutines.rs), a new signature, so it could not compile on the code before
- [x] Master's `// NOTE:` lines the port removed (ten notes, thirteen lines: nine tests of tests/coroutines.rs and the base64 step of src/v1/rest/users/messages/attachments/create.rs) come back as doc comments on the test they explained, and on the `content_bytes` field

## Notes on master's tests

- Kept, all 185 named tests, and the lib.rs doc example rewritten (it ran over a TLS stream, it now answers `HttpSend` with a platform stack). The coroutine tests run through io-http's layer, so their wire assertions are unchanged; a constructor's `Err` is the coroutine completing with no request asked (`refused`); `.max_page_size(n)` reads `Some(n)`.
- Changed inside a kept test: `batch_response_decodes_base64_bodies_and_retry_after` and `an_api_error_carries_what_its_headers_ask` lose their `keep_alive` assertions, the field being gone; `rejects_an_attachment_over_what_one_request_takes` runs the attachment that fits through the layer, where it asked its constructor before.
- tests/msgraph.rs (live, never run by this change) mints its app-only token with io-http's `HttpClientStd` (a client credentials POST, RFC 6749 §4.4) instead of io-oauth 0.8, which sits on master's io-http and cannot build beside the patched one.
- Added: src/v1/send.rs `a_request_asks_one_send_with_the_default_bounds`, `a_redirect_fails_with_its_url_kept_out_of_the_message`, `a_redirect_without_a_location_reads_as_an_api_error`, `a_host_failure_is_a_send_error`, `a_request_the_host_cannot_serialise_is_invalid`, `a_raw_body_is_bounded_by_its_caller`, `a_logged_url_keeps_no_userinfo_nor_query`; src/v1/client.rs `operations_address_the_mailbox_owner_with_the_credential`, `a_page_link_is_followed_with_its_page_size`, `a_refused_argument_asks_nothing`, `a_network_failure_is_told_from_a_refusal`, `async_operations_are_send`; tests/logs.rs `no_record_holds_the_token_or_a_link_query` (seen failing with the request URL logged whole, as master logged it).

## Left for the controller and the owner

- [x] Fresh review per area (core, folders, client): its fixes are E above
- [ ] A per-coroutine `NetProfile`: every request carries the default profile, a host serving several backends setting the one it runs. Trigger: an application host with a Graph backend beside others needing distinct TLS or proxy settings.
- [ ] Streaming the `$value` downloads with io-http's stream requests: master held them whole, so they stay whole, bounded by 256 MiB. Trigger: a message or an attachment past that bound, or memory pressure on a phone.
- [x] `trace!("out: {out:?}")` logged a page as master did, its `@odata.nextLink` and `@odata.deltaLink` with their tokens: ruled a leak by the controller on 2026-12-06 and fixed (E above).
- [ ] The doc of each ported function is master's struct doc then its constructor's doc, sometimes saying the same twice. Trigger: a doc pass.
- [ ] Master's `// NOTE:` comments left in files the port did not rewrite: src/v1/field.rs (one), src/v1/rest/users/todo/tasks/ical.rs (nine), src/v1/rest/users/contacts/vcard.rs (one), tests/msgraph.rs (several).
- [ ] Cargo.lock was resolved against the local io-http, io-free and pimalaya-stream (the `--config` path overrides): io-http's `coroutine-v2` branch is not on GitHub yet, so the git pins do not resolve; re-lock once it is pushed.
- [x] Fold the delta into the spec (errors.md, paging.md, messages.md, a new client capability), log, archive

## Review findings left for the owner

- [ ] Request bodies logged at trace by the crate itself: batch.rs's `trace!("requests: {requests:?}")` still prints each inner request's headers and JSON body (its URL now without its query), and every `trace!("out: {out:?}")` prints the item it read (a message, a contact, an event). Private content though not credentials, with the live CI job running `RUST_LOG=trace`.
- [ ] tests/coroutines.rs and tests/logs.rs do not compile with `--no-default-features --all-targets`, as on master: they use the coroutines without requiring the `client` feature (a `required-features` entry per test target, or a crate-level `#![cfg(feature = "client")]`, would fix it). The unit tests of src/v1/mod.rs, src/v1/rest/mod.rs and of the users modules (calendars, contact_folders, contacts, events, messages, attachments, todo lists and tasks) fail the same build too.
