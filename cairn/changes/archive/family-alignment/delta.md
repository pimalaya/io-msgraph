---
cairn: delta
change: family-alignment
---

## ADDED Requirements

### Requirement: A host never follows a redirect (client)
A host answering the requests of `Http` SHALL hand a 3xx response back unchanged and SHALL NOT follow it itself: every request carries the `Authorization` of `http_auth`, which following would send to an origin the coroutine never chose. No Graph coroutine asks io-http's `HttpRedirectDecide`; a host answers it to decide a redirect a coroutine asks about. The docs of `MsgraphClient` and `MsgraphClientAsync` SHALL say so, with the profile the host stamps (`HttpYield::set_profile`) and the read deadline `run` owes the coroutines, which read with none of their own.

### Requirement: The operations return their headers (client)
Every operation of the trait pair SHALL return `MsgraphSendOutput<T>`, the parsed response with its headers, where Gmail's returns the response alone: Graph tells a caller what to do next in its headers (`Retry-After` on a throttled request, the `request-id` to quote to support), which a caller needs on a success as on a failure.

### Requirement: The std client offers HTTP/1.1 (client)
`MsgraphClientStd` SHALL offer `http/1.1` through ALPN, as io-http's `HttpClientStd` does, unless `tls.rustls.alpn` names protocols, which then replace it, and its `Debug` SHALL show no credential.

## MODIFIED Requirements

### Requirement: Every operation is an async fn asking HttpSend (client)
Coroutine names take singular targets (`msgraph_message_list`, `msgraph_event_instance_list`); each coroutine takes the credential as `http_auth: &SecretString`, the whole `Authorization` header value.

### Requirement: Secrets stay out of logs, messages and Debug (client)
URLs and links print through io-http's `HttpUrlLog`: userinfo marked `[REDACTED]@`, query values redacted behind their keys, no fragment.

### Requirement: The client trait pair runs coroutines over Http (client)
The pair, `MsgraphClientError` and `IO` build under `client` with no std; `http_auth` gives the header value as a `SecretString`; the passthrough is `raw`; `http_send_error` walks the source chain with io-http's `http_send_error`.

### Requirement: The std client keeps one connection per origin (client)
`MSGRAPH_READ_TIMEOUT` is 60 s; `MsgraphClientStd::new` takes a `SecretString` and `MsgraphClientStdOptions`.

### Requirement: A redirect is never followed (errors)
The scenario's message and `Debug` show `https://[REDACTED]@other.example.com/v1.0/me?token=[REDACTED]`.

## REMOVED Requirements

None.
