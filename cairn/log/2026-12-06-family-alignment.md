---
cairn: log
change: family-alignment
landed: 2026-12-06
---

# The family's API shape

io-msgraph applied the owner's rulings of 2026-12-06 on the family's API shape (io-free cairn/changes/family-alignment), on io-http's `coroutine-v2` head 910c308.

- The credential is the whole `Authorization` header value, a `SecretString`: `http_auth()` in the trait pair, `http_auth: &SecretString` in every coroutine and `MsgraphRequest` builder, `MsgraphClientStd::new(http_auth, opts)` and its field `http_auth`; `MsgraphClientStdConnectOptions` is `MsgraphClientStdOptions`.
- Singular targets everywhere a list or a delta is named (`msgraph_message_list`, `message_list`, `MsgraphMessageListParams`, `msgraph_event_instance_list`), the module paths staying; `send` is `raw`.
- `MsgraphUrlLog` is gone: URLs and links print through io-http's `HttpUrlLog`, query keys kept with their values redacted.
- The `client` module builds under `client` with no std; the integration tests declare their features, so `--no-default-features --all-targets` builds.
- `MSGRAPH_READ_TIMEOUT` is 60 s; `MsgraphClientStd` offers `http/1.1` through ALPN by default instead of nothing.
- `http_send_error` calls io-http's walk; `MsgraphClientError::send_error` is gone, `MsgraphSendError::api` stays for Himalaya.
- The trait docs say the host stamps the profile, bounds the reads and never follows a redirect; the spec says why the operations return `MsgraphSendOutput<T>`.
- The scripted host takes the family's shape.

Capabilities moved: client (every operation an async fn, secrets out of logs, the trait pair, the std client; added: a host never follows a redirect, the operations return their headers, the std client offers HTTP/1.1), errors (the redirect scenario's shown URL).

Verified by `v1::client::tests::std_client_offers_http11_unless_the_options_name_protocols`, which failed on the old ALPN copy, and `v1::client::tests::std_client_debug_hides_its_credential`; every earlier test kept, the ones naming a renamed coroutine renamed with it, but `v1::send::tests::a_logged_url_keeps_no_userinfo_nor_query`, removed with `MsgraphUrlLog`.
