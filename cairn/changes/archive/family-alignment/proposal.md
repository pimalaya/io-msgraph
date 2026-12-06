---
cairn: change
id: family-alignment
status: landed
created: 2026-12-06
---

# One API shape across the io-free family

## Why

The cross-crate review of 2026-12-06 found the io-free ports drifting in shape, each drift costing an application host that implements several trait pairs one more rule to learn. The owner ruled on every item the same day: io-free's change family-alignment (~/code/pimalaya/io-free/cairn/changes/family-alignment/proposal.md, section "Owner rulings, 2026-12-06") holds the items and the rulings. io-http landed its part first (its change family-alignment, `coroutine-v2` head 910c308); io-msgraph builds on it, as io-jmap and io-gmail do.

## What

The rulings applied here, by number:

- 3: every coroutine keeps asking the default profile; the trait docs say the host stamps it (`HttpYield::set_profile`).
- 3a: `MSGRAPH_READ_TIMEOUT` goes from 30 s to 60 s, the family's deadline; `MsgraphClientStd` keeps relying on `HttpClientStd`'s deadlines; the trait docs say the coroutines read with no deadline of their own.
- 5: the credential is the whole `Authorization` header value, a `SecretString`: `http_auth() -> &SecretString` in the trait pair, the coroutines and `MsgraphRequest` builders taking `http_auth: &SecretString` in place of `auth: &HttpAuthBearer`, `MsgraphClientStd::new(http_auth: SecretString, opts)` and its field `http_auth`; `MsgraphClientStdConnectOptions` becomes `MsgraphClientStdOptions`, the client having no `connect`.
- 6: `MsgraphClientError::http_send_error` and `MsgraphSendError::http_send_error` call io-http's `http_send_error`; `MsgraphClientError::send_error` goes (no consumer); `MsgraphSendError::api` stays, Himalaya reading it (src/msgraph/client.rs, src/msgraph/backend.rs).
- 7: the trait docs carry the redirect paragraph adapted from io-oauth's, and the client spec the requirement that a host hands a 3xx back unchanged and never follows it.
- 7b: does not apply: Graph has no discovery, and no coroutine follows a redirect.
- 8: `MsgraphUrlLog` goes; every URL prints through io-http's `HttpUrlLog` (query keys kept, values redacted, userinfo marked). Every printing site is under `client`, so io-http stays a `client` dependency.
- 9: `MsgraphClientStd` no longer overwrites the layer's ALPN with the empty `tls.rustls.alpn` of the default options: it offers `http/1.1`, a non-empty list replacing it.
- 10: the `client` module (the trait pair, `MsgraphClientError`, `IO`) builds under `client`, with no std; `MsgraphClientStd`, its options and `MSGRAPH_READ_TIMEOUT` under `std`. The integration tests declare their features, so `--no-default-features --all-targets` builds.
- 11: the passthrough `send` becomes `raw`; every plural target is singular in the coroutines, the client methods and the types named after them (`msgraph_messages_list` to `msgraph_message_list`, `msgraph_event_instances` to `msgraph_event_instance_list`, `MsgraphMessagesListParams` to `MsgraphMessageListParams`, the full list in CHANGELOG.md), the module paths mirroring Graph's REST segments staying; the client spec says why the trait returns `MsgraphSendOutput<T>`.
- 13: the scripted host (src/script.rs) takes the family's shape: replies of every kind, `RedirectDecide` answered as the layer does, `Run::requests`, `send_with(status, headers)`.

Rulings 4 and 12 do not concern io-msgraph.
