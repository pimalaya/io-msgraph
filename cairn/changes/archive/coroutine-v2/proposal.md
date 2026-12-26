---
cairn: change
id: coroutine-v2
status: landed
created: 2026-12-06
---

# io-msgraph on io-free, over io-http's exchange request

## Why

The owner ruled on 2026-12-05 (io-free cairn/changes/family-migration, "Owner rulings, 2026-12-05 evening") that every Pimalaya protocol crate moves to io-free, one coroutine model per crate, applications being io-free hosts. io-http now defines `HttpSend` (a request and its `NetProfile` up, an owned response back) and `HttpLayer`, which answers it over io-free's network requests with one connection per origin. io-jmap moved first and is the template of the HTTP API crates; io-msgraph follows it.

Master io-msgraph drives its own state machines (`MsgraphCoroutine::resume`, `MsgraphYield::WantsRead/WantsWrite`, `msgraph_try!`) over io-http 0.9's `Http11Send`, its 69 coroutine structs each wrapping `MsgraphSend`, and the two `$value` downloads repeating the HTTP plumbing; its std client wraps one boxed stream to `graph.microsoft.com`, which the caller replaces when it breaks.

## What

- Every coroutine becomes a plain `async fn` named after its struct (`MsgraphMailFolderGet` gives `msgraph_mail_folder_get`), taking `Io<V>` then the arguments of master's `new`, bounded by `Yields<HttpSend>` only. A second constructor becomes a function of its own (`from_link` gives `msgraph_messages_delta_from_link`, `with_params` gives `msgraph_messages_delta_with_params`); the `max_page_size` builder becomes a trailing `max_page_size: Option<u32>` argument of every function of a coroutine that had it. `MsgraphPageGet` gives `msgraph_page_get`, `MsgraphBatch` gives `msgraph_batch`: 79 functions in all, beside the two exchanges.
- One exchange, src/v1/send.rs: `MsgraphSend` splits into `MsgraphRequest` (the request builder: `get`, `delete`, `post_json`, `patch_json`, `post_text`, `get_bytes`, `with_method`, `header`, `max_page_size`) and `msgraph_send` (one `HttpSend`, the JSON parsed) beside `msgraph_send_bytes` (the `$value` downloads, the body whole and bounded by its caller). Every coroutine is a URL, a `MsgraphRequest` and one of the two.
- Redirects come back as values (`HttpRedirect::from_response`) and are never followed: `UnexpectedRedirect` carries the URL, shown without userinfo, query or fragment. `$batch` stays one `HttpSend`; its `Retry-After` parsing is master's, the wait it implies the caller's. Paging stays master's: each page one `HttpSend`, a link off the Graph origin refused before anything is asked.
- `keep_alive` goes from `MsgraphSendOutput` and `MsgraphApiError`: connections are the host's.
- `MsgraphClient`/`MsgraphClientAsync`, a trait pair written once by a macro, every operation a default over `run` plus two accessors (credential, mailbox owner), on io-jmap's model; `MsgraphClientStd` implements it over io-http's `HttpClientStd`, reads bounded by 30 s as master's stream was. `MsgraphClientStdError` becomes `MsgraphClientError`, with `http_send_error`.
- The TLS features go (`rustls-ring`, `rustls-aws`, `native-tls`, `vendored`) with anyhow and the `Tls` re-export: the application enables a provider on pimalaya-stream. `default` is `client` and `std`.
- io-free, io-http and pimalaya-stream come by `[patch.crates-io]` git pins on their `coroutine-v2` branches; deny.toml already allows the pimalaya organisation.

Out of scope: an io-pim backend, a per-coroutine `NetProfile` parameter, streaming the `$value` downloads (master holds them whole).
