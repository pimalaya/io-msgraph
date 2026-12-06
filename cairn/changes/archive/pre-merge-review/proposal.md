---
cairn: change
id: pre-merge-review
status: landed
created: 2026-12-06
---

# Pre-merge review fixes

## Why

The coherence review of 2026-12-06, run before `coroutine-v2` is squashed into master, named io-msgraph several times. The port had brought thiserror back (GUIDELINES crate-008), the crate's errors having been written by hand since 0.3.1, and `MsgraphSendError` printed the cause it also returned as `source()` (crate-009), so a chain walked by a caller repeated "HTTP send failed: connect: ..." twice. The coroutines writing a resource traced the whole body they send, `msgraph_batch` each call with its headers and body, against the owner's ruling that a request body is never logged. `MsgraphApiError::is_retryable` read a 5xx PUT or DELETE as worth sending again, though a 5xx may come after the request landed, against the family's rule that only a safe method is worth sending again on a 5xx. The trait method `me` named no target, the crate kept its own 60 s read timeout beside io-http's `HTTP_READ_TIMEOUT`, the trait docs never said which requests the layer sends again, the scripted host lacked the family's `wire()`, and AGENTS.md put the trait pair under `std`. The crate did not pin io-proxy, which pimalaya-stream's `net` needs from its branch. The `[Unreleased]` CHANGELOG mixed noun phrases with past-tense summaries and kept two entries for one options struct.

## What

- `MsgraphSendError` and `MsgraphClientError` written by hand, thiserror removed; no `Display` prints the error it wraps, `Api` and both `MsgraphClientError` variants transparent.
- No coroutine traces the body it sends: the body traces dropped, `msgraph_exchange` tracing the body length, and the `Debug` of `MsgraphBatchRequest` showing its body as a byte count and its credential headers redacted.
- `MsgraphApiError::is_retryable`: a 429 whatever the method, a 5xx on a safe method only (GET, HEAD, OPTIONS, TRACE).
- The trait method `me` renamed `user_get`.
- `MSGRAPH_READ_TIMEOUT` removed: `MsgraphClientStdOptions::read_timeout` defaults to io-http's `HTTP_READ_TIMEOUT`, 60 s as before.
- The resend paragraph in the `MsgraphClient` doc, `MsgraphClientAsync` referring to it.
- src/script.rs gains `Run::wire` and `wire`, used by a test.
- AGENTS.md names the `client` gate of the trait pair and no thiserror.
- io-proxy pinned on `coroutine-v2`; the lock re-locked on the family's pushed heads.
- The minimum supported Rust version rises from 1.89 to 1.92, one MSRV for the whole family (owner ruling of 2026-12-06).
- CHANGELOG `[Unreleased]` items opening with a past-tense summary, the options entries folded into one.

Capabilities: errors, client.
