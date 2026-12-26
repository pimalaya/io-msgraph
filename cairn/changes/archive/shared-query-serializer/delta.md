---
cairn: delta
change: shared-query-serializer
---

## ADDED Requirements

### Requirement: Query parameters are written whole or the request is refused (errors)
Query parameters SHALL be flattened by io-http's `http_query_serialize` (`io_http::rfc3986::query`, the family's one serializer, which `client` turns on through `io-http/serde`): the crate SHALL hold no serializer of its own. It fails with `HttpQuerySerializeError` on a value it cannot flatten (anything but a flat struct of scalars, options and sequences), returning none of the pairs gathered before the failure. A coroutine taking a params struct SHALL return that failure as `MsgraphSendError::InvalidRequest`, whose message holds the cause once and which returns no source, and SHALL NOT ask the request without its parameters. No params struct of the crate can hold such a value today: each field is an `Option` of a `u32`, a `&str` or a `bool`.

#### Scenario: A params struct holding a nested struct
- GIVEN a params struct with a `$top` field and a nested struct field
- WHEN a URL is built as a listing builds it, `http_query_serialize` under `?`
- THEN it fails with `InvalidRequest` reading "Invalid Microsoft Graph request: HTTP serialize query failed: parameters must be a flat struct of scalars and sequences", with no source, rather than giving a URL with an empty query

## MODIFIED Requirements

None.

## REMOVED Requirements

None.
