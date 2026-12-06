---
cairn: log
change: coroutine-v2
landed: 2026-12-06
---

# io-msgraph on io-free, over io-http's exchange request

The owner ruled on 2026-12-05 (io-free cairn/changes/family-migration, "Owner rulings, 2026-12-05 evening") that every Pimalaya protocol crate moves to io-free, one coroutine model per crate, applications being io-free hosts. io-msgraph drove its own state machines (`MsgraphCoroutine::resume`, `MsgraphYield::WantsRead/WantsWrite`, `msgraph_try!`) over io-http 0.9's `Http11Send`: 69 coroutine structs each wrapping `MsgraphSend`, the two `$value` downloads repeating the HTTP plumbing, and a std client wrapping one boxed stream to `graph.microsoft.com` that the caller replaced when it broke. io-jmap moved first and is the template the port followed.

## What landed

- Every coroutine is a plain `async fn` named after its old struct in snake case (`MsgraphMailFolderGet` gives `msgraph_mail_folder_get`), taking `Io<V>` then the arguments of the old constructor, bounded by `Yields<HttpSend>` only. A second constructor became a function of its own (`msgraph_messages_delta_from_link`, `msgraph_messages_delta_with_params`); the `max_page_size` builder became a trailing `max_page_size: Option<u32>` argument of every function whose struct had it, `msgraph_messages_delta` included. `MsgraphPageGet` gives `msgraph_page_get`, `MsgraphBatch` gives `msgraph_batch`: 79 functions beside the two exchanges. The single-constructor coroutines were rewritten by a script, the paged ones and the two `$value` downloads by hand, every file read back after. A constructor's refusal is now the coroutine completing with no request asked.
- One exchange, src/v1/send.rs: `MsgraphSend` split into `MsgraphRequest` (the request builder) and `msgraph_send` (one `HttpSend`, the JSON parsed) beside `msgraph_send_bytes` (the `$value` downloads, the body whole and bounded by its caller, 256 MiB for the two downloads as the old exchange bounded them). `MsgraphSendError` is on thiserror.
- `keep_alive` went from `MsgraphSendOutput` and `MsgraphApiError`, and with it the connection reuse flag the errors spec named (a batch item read as reusable): connections are the host's. A request the host cannot serialise is refused by io-http's layer before connecting, where the old coroutine refused it at its first resume.
- Redirects come back as values (`HttpRedirect::from_response`) and are never followed: `UnexpectedRedirect` carries the URL, shown without userinfo, query or fragment. `$batch` stays one `HttpSend`, its `Retry-After` parsing unchanged. Paging is unchanged: each page one `HttpSend`, a link off the Graph origin refused before anything is asked.
- Logs, messages and `Debug` keep links' tokens out: `MsgraphUrlLog` for every logged URL, and a hand-written `Debug` on `MsgraphSendError`, `MsgraphPage`, `MsgraphBatchRequest` and `MsgraphBatchResponse`. The old code logged the request URL whole.
- `MsgraphClient` and `MsgraphClientAsync`, written once by `msgraph_client_methods!` (`send` and `page_get` by hand, being generic), each require `run`, `http_auth` and `user_id`; `MsgraphClientStd` implements them over io-http's `HttpClientStd`, reads bounded by `MSGRAPH_READ_TIMEOUT` (30 s, what the old stream waited). The stream-taking `MsgraphClientStd::new`, `MsgraphClientStd::connect`, `set_stream` and `MsgraphStream` went; they were never requirements of their own. `MsgraphClientStdError` became `MsgraphClientError`, and both it and `MsgraphSendError` gained `http_send_error`, `None` for Graph's own errors and for a request refused before any byte was sent, as io-jmap and io-gmail give it.
- The TLS features (`rustls-ring`, `rustls-aws`, `native-tls`, `vendored`), anyhow and the `Tls` re-export went: the application enables a provider on pimalaya-stream. `default` is `client` and `std`. io-free, io-http and pimalaya-stream come by `[patch.crates-io]` git pins on their `coroutine-v2` branches.
- lib.rs header and its example (a host answering `HttpSend`), README, AGENTS.md, CHANGELOG and the live job's features in .github/workflows/tests.yml follow.

A fresh review on 2026-12-06 brought four fixes: `http_send_error` giving `None` for a refusal (test `http_send_error_is_none_for_a_refusal`, seen failing first); no link logged or printed with its query, the `trace!("out: {out:?}")` of a page having been ruled a leak by the controller (test tests/logs.rs `no_record_holds_the_token_of_a_link_graph_answered`, seen failing first); `msgraph_messages_delta` taking `max_page_size` last as the other functions do (test `messages_delta_takes_the_page_size_last`, a new signature); and the ten `// NOTE:` lines of master the port removed brought back as doc comments.

## Tests

All 185 named tests of master kept under their names, the lib.rs doc example rewritten. The coroutine tests run through io-http's real layer over canned bytes, so their wire assertions are unchanged; `.max_page_size(n)` reads `Some(n)`. `batch_response_decodes_base64_bodies_and_retry_after` and `an_api_error_carries_what_its_headers_ask` lost their `keep_alive` assertions; `rejects_an_attachment_over_what_one_request_takes` runs the attachment that fits through the layer. tests/msgraph.rs (live, not run) mints its app-only token with io-http's `HttpClientStd` instead of io-oauth 0.8, which cannot build beside the patched io-http. Tests were added for the exchange (one send with the default bounds, redirects, host failure, an unserialisable request, the raw bound, the logged URL), the client (mailbox owner and credential, a page link with its page size, a refused argument, the network told from a refusal, `Send` futures) and the logs (`no_record_holds_the_token_or_a_link_query`, seen failing with the request URL logged whole).

## How it was verified

The suite through scripted hosts (src/script.rs for the unit tests, tests/common.rs driving coroutines inside io-http's real layer, `refused` checking a coroutine asks nothing); the review fixes each with a test seen failing first, but the page size one, which could not compile on the code before. No live test was run.

## Left open

These tasks of the change stay unticked, for the owner or for other repositories:

- A per-coroutine `NetProfile`: every request carries the default profile. Trigger: an application host with a Graph backend beside others needing distinct TLS or proxy settings.
- Streaming the `$value` downloads with io-http's stream requests: they stay whole, bounded by 256 MiB. Trigger: a message or an attachment past that bound, or memory pressure on a phone.
- The doc of each ported function repeats the old struct doc then its constructor's. Trigger: a doc pass.
- Master's `// NOTE:` comments in files the port did not rewrite: src/v1/field.rs (one), src/v1/rest/users/todo/tasks/ical.rs (nine), src/v1/rest/users/contacts/vcard.rs (one), tests/msgraph.rs (several).
- Cargo.lock was resolved against local checkouts of io-http, io-free and pimalaya-stream: io-http's `coroutine-v2` branch is not on GitHub yet, so re-lock once it is pushed.
- Review findings: batch.rs's `trace!("requests: {requests:?}")` still prints each inner request's headers and JSON body, and every `trace!("out: {out:?}")` the item it read, private content though not credentials, while the live CI job runs with `RUST_LOG=trace`; tests/coroutines.rs, tests/logs.rs and several unit test modules do not compile with `--no-default-features --all-targets`, as on master.

Capabilities moved: client (new: "Every operation is an async fn asking HttpSend", "Secrets stay out of logs, messages and Debug", "The client trait pair runs coroutines over Http", "The std client keeps one connection per origin"), errors ("A redirect is never followed" added; "An API error carries what the answer asks of the caller", "A request that cannot be serialised is refused unsent" and "A response carries its headers" replaced), messages ("A raw download is bounded" added), paging ("A link is followed on the Graph origin only" names `msgraph_page_get` and the `_from_link` functions).
