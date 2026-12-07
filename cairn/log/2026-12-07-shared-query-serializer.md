---
cairn: log
change: shared-query-serializer
landed: 2026-12-07
---

# The query serializer moves to io-http

The crate's own serde serializer (src/v1/query.rs, one of the five copies the coroutine-v2 audit of 2026-12-06 found) is gone for io-http's `rfc3986::query`, at io-http 08724f7 behind its `serde` feature, which `client` turns on. `to_query_pairs` and `MsgraphQueryError` are `http_query_serialize` and `HttpQuerySerializeError`. The old module was compiled without `client`, where nothing called it; io-http being optional, the serializer now comes with `client` only.

The copy swallowed a failure: `to_query_pairs` ended in `unwrap_or_default()`, so a value it refused gave no pair, and the thirteen coroutines calling it sent their request with a bare `?`. Each now propagates the failure with `?`, and `From<HttpQuerySerializeError> for MsgraphSendError` gives `InvalidRequest` holding the cause's message, as io-gmail's conversion does: the variant returns no source, so the cause is said once.

No params struct of the crate can hold a value the serializer refuses (every field is an `Option<u32>`, an `Option<&str>` or an `Option<bool>`, and the coroutines take the structs by their concrete type), so no public call could fail, before or after. The test builds a URL the way the thirteen sites do, the same statement in a closure, over a test struct holding a nested struct beside `$top`. On a scratch copy of the code before, with the line the sites had, it failed: `called Result::unwrap_err() on an Ok value: Url { .. path: "/v1.0/me/mailFolders", query: Some(""), .. }`.

Nothing changes on the wire: every site keeps `url.query_pairs_mut().extend_pairs(..)`, a bare `?` when no parameter is set, where io-http's `http_query_append` would drop it. No test pins that `?` here.

Cargo.lock moved to io-http 08724f7 and io-free 840cad1, and nothing else. The pumps over the `Http` vocabulary, which never reads, take io-free's `ReadBufferNone` in place of a one-byte `ReadBuffer`: the doc example of src/lib.rs, src/script.rs and tests/common.rs. `NetError` is non-exhaustive from io-free 840cad1 on: the crate matches over it nowhere, it only builds its variants in tests.

Capabilities moved: errors ("Query parameters are written whole or the request is refused" added).

Verified by tests: `a_parameter_the_serializer_refuses_fails_the_call` (src/v1/send.rs), new, seen failing on the code before as said above; `query_pairs_rename_to_odata_options` kept on io-http's function, since it pins the OData names of `MsgraphMailFolderListParams`; every other test passes unchanged, none removed.
