---
cairn: change
id: shared-query-serializer
status: landed
created: 2026-12-07
---

# The query serializer moves to io-http

## Why

The coroutine-v2 audit of 2026-12-06 found five copies of one serde serializer flattening a params struct into URL query pairs, src/v1/query.rs here among them. Owner ruling of 2026-12-06: one copy, in io-http, behind its `serde` feature (io-http 08724f7, `io_http::rfc3986::query`; its cairn change `query-serializer` compares the five copies).

io-msgraph's copy carried the defect the audit named: `to_query_pairs` ended in `unwrap_or_default()`, so a value the serializer refuses gave no pair at all, the ones gathered before the refusal included, and the thirteen coroutines calling it sent their request with a bare `?`: no `$top`, no `$filter`, no error.

io-free 840cad1 also brings `ReadBufferNone`, the host buffer of a pump whose vocabulary never reads, and marks `NetError` non-exhaustive.

## What

- Cargo.lock re-locked on io-http 08724f7 and io-free 840cad1; `client` turns on `io-http/serde`.
- src/v1/query.rs is deleted. It was compiled without `client`, where nothing called it; io-http is optional, so the serializer now comes with `client` only.
- The thirteen call sites name `http_query_serialize` and propagate its failure with `?`. `From<HttpQuerySerializeError> for MsgraphSendError` gives `InvalidRequest` holding the cause's message, as io-gmail's conversion does: the variant returns no source, so the cause is said once (GUIDELINES crate-009).
- Nothing changes on the wire. Every site keeps `url.query_pairs_mut().extend_pairs(..)`, a bare `?` when no parameter is set; io-http's `http_query_append` would drop it, so it is not used.
- The pumps over the `Http` vocabulary (the doc example of src/lib.rs, src/script.rs, tests/common.rs) take `ReadBufferNone::default()` in place of `ReadBuffer::new(1, 1)`. No code of the crate matches over `NetError`.

## The test, and its limit

No params struct of the crate can hold a value the serializer refuses: every field is an `Option<u32>`, an `Option<&str>` or an `Option<bool>`, and the coroutines take those structs by their concrete type. So no public call can be made to fail, before or after, and the test cannot go through a coroutine without changing one for the test's sake.

`a_parameter_the_serializer_refuses_fails_the_call` (src/v1/send.rs) builds a URL the way the thirteen sites do, the same statement in a closure returning `MsgraphSendError`, over a test struct holding a nested struct beside `$top`. With the line the sites had before (`extend_pairs(to_query_pairs(params))`), it fails on a scratch copy of the code before: the URL comes back `Ok`, its query empty, `$top` lost.

## Breaking

| Was | Is |
|-----|----|
| `io_msgraph::v1::query::to_query_pairs(&T) -> Vec<(String, String)>` | `io_http::rfc3986::query::http_query_serialize(&T) -> Result<Vec<(String, String)>, HttpQuerySerializeError>` |
| `io_msgraph::v1::query::MsgraphQueryError` | `io_http::rfc3986::query::HttpQuerySerializeError` |
| `v1::query` built without `client` | io-http's module, with `client` |

Added: `impl From<HttpQuerySerializeError> for MsgraphSendError`.
