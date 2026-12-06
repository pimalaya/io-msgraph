---
cairn: tasks
change: pre-merge-review
---

# Tasks

- [x] `MsgraphSendError` (src/v1/send.rs) and `MsgraphClientError` (src/v1/client.rs) written by hand; thiserror removed from Cargo.toml and AGENTS.md
- [x] Test `no_error_message_repeats_its_source` (src/v1/client.rs), seen failing on the code before ("Microsoft Graph HTTP request failed: HTTP send failed: connect: Stream ended before the read completed" above its source)
- [x] Body traces dropped from `msgraph_mail_send`, the message, event, contact, To Do task and list, calendar, mail folder and contact folder creations and updates; `msgraph_attachment_create` traces the content length in place of the name and content type; `msgraph_exchange` traces the body length; `MsgraphBatchRequest`'s `Debug` shows a byte count and redacts the credential headers, `MsgraphBatchResponse`'s too
- [x] Test `no_request_body_is_logged` (tests/logs.rs), seen failing on the code before: the batch request's `Debug` printed the body and the `Authorization` value, and with that check set aside the records held nineteen body traces
- [x] `MsgraphApiError::is_retryable` keyed on a safe method for a 5xx; test `a_server_error_is_retryable_only_where_a_repeat_is_safe` extended with a DELETE answered 503, seen failing on the code before
- [x] Trait method `me` renamed `user_get` (src/v1/client.rs, its doc example and tests, tests/msgraph.rs)
- [x] `MSGRAPH_READ_TIMEOUT` removed; the std options default to io-http's `HTTP_READ_TIMEOUT`
- [x] Resend paragraph in the `MsgraphClient` doc, `MsgraphClientAsync` referring to it
- [x] src/script.rs: `Run::wire` and `wire`, used by `a_request_asks_one_send_with_the_default_bounds`
- [x] AGENTS.md: the trait pair under `client`, no thiserror (README already said so)
- [x] io-proxy pinned on `coroutine-v2` (deny.toml allows the pimalaya org already); Cargo.lock re-locked: io-free 45a7cce, io-http 8e83850, io-proxy c30ace1 (from git, no longer crates.io), pimalaya-stream f204308
- [x] `rust-version` raised to 1.92 in Cargo.toml (no other file names the MSRV)
- [x] CHANGELOG `[Unreleased]`: entries for the error messages, the body logs, `is_retryable`, `user_get`, the read timeout and the MSRV; the `MsgraphClientStdConnectOptions` entries folded into one; every item opening with a past-tense summary
- [x] Spec folded (errors, client), log written, change archived
