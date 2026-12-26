---
cairn: delta
change: family-rulings-2026-12-07
---

# Delta

## ADDED Requirements

### Requirement: Public-API tests live in tests/
A test going through the public API SHALL live in tests/, grouped by topic (client, coroutines, resources, logs, one file per projection, the live suite); src/ SHALL hold only the unit tests of private items. The scripted host answering each `HttpSend` with the next canned reply SHALL live in tests/scripted/mod.rs, the layer host in tests/common.rs, the fold helpers of the projection tests in tests/folding/mod.rs. No test SHALL widen the API.

## MODIFIED Requirements

### Requirement: The client trait pair runs coroutines over Http
`MsgraphClient`, `MsgraphClientAsync` and `IO` in `v1::client`, and `MsgraphClientError` in `v1::client::error`, SHALL build under the `client` feature with no std; `MsgraphClientOptions` in `v1::client::connect` and `MsgraphClientStd` in `v1::client::std` under `std`, client/connect.rs sitting behind `std` because io-http gates `HTTP_READ_TIMEOUT`, the options' default, on its `net` until its own split. No item SHALL be re-exported. The pair SHALL each require `run`, running a coroutine over io-http's `Http` vocabulary, `http_auth` (the whole `Authorization` header value, a `SecretString`) and `user_id`, and SHALL give the operations as defaults over them, named Target_Verb after their coroutine (`user_get` runs `msgraph_user_get`), from one list expanded twice (`msgraph_client_methods!`), plus `raw`, running `msgraph_send` on a `MsgraphRequest` the caller built; the async twin's futures SHALL be `Send`. `MsgraphClientError::http_send_error` and `MsgraphSendError::http_send_error` SHALL give the HTTP exchange failure an error comes from (`Connect`, `Net`, or a `Send` reading the response), both walking the source chain with io-http's `http_send_error`, `None` for a failure of Graph's own and `None` for a request refused before any byte of it was sent (`HttpSendError::is_refused`: an unsupported scheme, a URL with no host, a head that cannot be serialised).

### Requirement: The std client keeps one connection per origin
`MsgraphClientStd` SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, opened at the first request and reopened once the server closed it, a read, a connect, a TLS handshake and a write waiting `read_timeout` at most (60 s by default, io-http's `HTTP_READ_TIMEOUT`, the family's deadline). `MsgraphClientStd::new` SHALL take the header value as a `SecretString` and `MsgraphClientOptions`. Building it SHALL open nothing. The crate SHALL pick no TLS provider.

### Requirement: The std client offers HTTP/1.1
`MsgraphClientStd` SHALL offer `http/1.1` through ALPN, as io-http's `HttpClientStd` does, unless `tls.rustls.alpn` names protocols, which then replace it, and its `Debug` SHALL show no credential.

#### Scenario: Default options
- GIVEN the default `MsgraphClientOptions`
- WHEN a `MsgraphClientStd` is built
- THEN its layer offers `http/1.1`

## REMOVED Requirements

None.
