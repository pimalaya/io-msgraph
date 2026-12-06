---
cairn: log
change: pre-merge-review
landed: 2026-12-06
---

# Pre-merge review fixes

The coherence review of 2026-12-06 found io-msgraph deriving its errors with thiserror again, which the port had brought back though the crate wrote them by hand since 0.3.1, and `MsgraphSendError` printing the cause it also returned as `source()`. Every error is now written by hand (GUIDELINES crate-008) and says its own level only (crate-009); `Api` and both variants of `MsgraphClientError` stay transparent, as `http_send_error` relies on.

No coroutine logs the body it sends any more, at any level: the traces of the mail, message, event, contact, To Do, calendar and folder writes are gone, `msgraph_attachment_create` traces the content length, the exchange the body length, and the `Debug` of `MsgraphBatchRequest`, which `msgraph_batch` traces, shows its body as a byte count and redacts its credential headers. This closes the open finding of the coroutine-v2 log on batch.rs's request trace; the `out: ...` traces of response bodies stay, as the spec allows, and CI runs the suites at debug level.

`MsgraphApiError::is_retryable` reads a 5xx as worth sending again for a safe method only, a PUT or a DELETE no longer, following the family's rule that a 5xx may have landed; a 429 stays retryable whatever the method. The trait docs say no write is sent again on a lost connection. The trait method `me` is `user_get`. `MSGRAPH_READ_TIMEOUT` is gone: the std options default to io-http's `HTTP_READ_TIMEOUT`, 60 s as before. The scripted host gained `wire()`. io-proxy is pinned on `coroutine-v2` and the lock re-locked on the family's pushed heads (io-free 45a7cce, io-http 8e83850, io-proxy c30ace1, pimalaya-stream f204308), which closes the coroutine-v2 log's re-lock item; the MSRV rose to 1.92, the family's single one.

Capabilities moved: errors ("An error message says its own level once" added; "A request is retryable only where a repeat is safe" reworded to safe methods), client ("A request body is never logged" and "A write is never sent again" added; the trait pair names `user_get`, the std client reads io-http's `HTTP_READ_TIMEOUT`).

Verified by tests: `no_error_message_repeats_its_source` (src/v1/client.rs), `no_request_body_is_logged` (tests/logs.rs) and the DELETE case of `a_server_error_is_retryable_only_where_a_repeat_is_safe` (tests/coroutines.rs), each seen failing on the code before; every other test passes unchanged, none removed, the scripted request test checking the wire too.
