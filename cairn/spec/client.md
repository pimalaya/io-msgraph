---
cairn: spec
capability: client
status: current
---

# Coroutines and client

How a host runs the coroutines: the one exchange each asks, what the library lets out of it in logs, messages and `Debug`, and the `MsgraphClient` and `MsgraphClientAsync` trait pair with the std client implementing it.

### Requirement: Every operation is an async fn asking HttpSend
Every coroutine SHALL be a plain `async fn` on io-free, named `msgraph_` then its resource and operation in snake case (`msgraph_mail_folder_get`), one started from a link or from parameters taking the suffix `_from_link` or `_with_params`, taking `Io<V>`, then the credential as `http_auth: &SecretString` (the whole `Authorization` header value, `Bearer` and the token), then its arguments, its target singular (`msgraph_message_list`, `msgraph_event_instance_list`), a coroutine that can ask a page size taking `max_page_size: Option<u32>` last, and SHALL bound its vocabulary by `Yields<HttpSend>` only, so that a host answers it with io-http's layer or with an HTTP stack of its own. Every request SHALL go through one exchange, `msgraph_send` (JSON) or `msgraph_send_bytes` (a `$value` body), each asking exactly one `HttpSend` with the default `NetProfile`; a coroutine refusing its arguments SHALL ask nothing. No output SHALL carry `keep_alive`: connections are the host's.

#### Scenario: A platform HTTP stack
- GIVEN a host answering `HttpSend` with its own stack
- WHEN `msgraph_user_get` runs for `me`
- THEN the host receives one `GET /v1.0/me` and the coroutine completes with the user it answered, no network request asked

#### Scenario: An id refused before anything is asked
- GIVEN the user id `..`
- WHEN `msgraph_user_get` runs
- THEN it completes with `InvalidRequest` and no request is asked

### Requirement: Secrets stay out of logs, messages and Debug
The library SHALL log a request URL, and a link Graph issued, through io-http's `HttpUrlLog`: its userinfo marked `[REDACTED]@`, its query values redacted behind their keys, no fragment, a paging or delta link carrying its token in its query. The message and the `Debug` of `MsgraphSendError::UnexpectedRedirect` SHALL show its URL the same way, and so SHALL the `Debug` of `MsgraphPage` its `next_link` and `delta_link`, the `Debug` of `MsgraphBatchRequest` its `url`, and the `Debug` of `MsgraphBatchResponse` the `@odata.nextLink` and `@odata.deltaLink` of its body, so that neither `trace!("out: ..")` nor a caller printing an output shows a token.

#### Scenario: A delta link carrying its token
- GIVEN the bearer token `hunter2` and the link `https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=s3cr3t`
- WHEN `msgraph_message_delta_from_link` and `msgraph_page_get` run with trace logging on
- THEN a record shows `https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=[REDACTED]`, and no record holds `hunter2` or `s3cr3t`

#### Scenario: A page answering both links
- GIVEN a delta page answering an `@odata.nextLink` holding `$skiptoken=n3xtt0ken` and an `@odata.deltaLink` holding `$deltatoken=d3ltat0ken`, and a batch whose request URL holds `$skiptoken=b4tcht0ken` and whose inner response answers a next link holding `inn3rt0ken`
- WHEN `msgraph_message_delta_from_link`, `msgraph_page_get` and `msgraph_batch` run with trace logging on, and the caller prints the delta output with `Debug`
- THEN no record and no `Debug` holds any of the four tokens, and the `Debug` shows `https://graph.microsoft.com/v1.0/me/messages/delta`

### Requirement: The client trait pair runs coroutines over Http
`MsgraphClient`, `MsgraphClientAsync` and `IO` in `v1::client`, and `MsgraphClientError` in `v1::client::error`, SHALL build under the `client` feature with no std; `MsgraphClientOptions` in `v1::client::connect` and `MsgraphClientStd` in `v1::client::std` under `std`, client/connect.rs sitting behind `std` because io-http gates `HTTP_READ_TIMEOUT`, the options' default, on its `net` until its own split. No item SHALL be re-exported. The pair SHALL each require `run`, running a coroutine over io-http's `Http` vocabulary, `http_auth` (the whole `Authorization` header value, a `SecretString`) and `user_id`, and SHALL give the operations as defaults over them, named Target_Verb after their coroutine (`user_get` runs `msgraph_user_get`), from one list expanded twice (`msgraph_client_methods!`), plus `raw`, running `msgraph_send` on a `MsgraphRequest` the caller built; the async twin's futures SHALL be `Send`. `MsgraphClientError::http_send_error` and `MsgraphSendError::http_send_error` SHALL give the HTTP exchange failure an error comes from (`Connect`, `Net`, or a `Send` reading the response), both walking the source chain with io-http's `http_send_error`, `None` for a failure of Graph's own and `None` for a request refused before any byte of it was sent (`HttpSendError::is_refused`: an unsupported scheme, a URL with no host, a head that cannot be serialised).

#### Scenario: An operation addresses the mailbox owner
- GIVEN a client whose user id is `alice@example.org`
- WHEN `mail_folder_get("inbox")` runs
- THEN the request goes to `/v1.0/users/alice@example.org/mailFolders/inbox` with the client's bearer token

#### Scenario: A request refused before it was sent
- GIVEN a request to an `ftp://` URL, or one whose method is `GE T`
- WHEN io-http's layer refuses it before opening any connection
- THEN `http_send_error` gives `None`, on the `MsgraphSendError` as on the `MsgraphClientError` it converts to

### Requirement: The std client keeps one connection per origin
`MsgraphClientStd` SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, opened at the first request and reopened once the server closed it, a read, a connect, a TLS handshake and a write waiting `read_timeout` at most (60 s by default, io-http's `HTTP_READ_TIMEOUT`, the family's deadline). `MsgraphClientStd::new` SHALL take the header value as a `SecretString` and `MsgraphClientOptions`. Building it SHALL open nothing. The crate SHALL pick no TLS provider.

### Requirement: A host never follows a redirect
A host answering the requests of `Http` SHALL hand a 3xx response back unchanged and SHALL NOT follow it itself: every request carries the `Authorization` of `http_auth`, which following would send to an origin the coroutine never chose. No Graph coroutine asks io-http's `HttpRedirectDecide`; a host answers it to decide a redirect a coroutine asks about. The docs of `MsgraphClient` and `MsgraphClientAsync` SHALL say so, with the profile the host stamps (`HttpYield::set_profile`) and the read deadline `run` owes the coroutines, which read with none of their own.

### Requirement: The operations return their headers
Every operation of the trait pair SHALL return `MsgraphSendOutput<T>`, the parsed response with its headers, where Gmail's returns the response alone: Graph tells a caller what to do next in its headers (`Retry-After` on a throttled request, the `request-id` to quote to support), which a caller needs on a success as on a failure.

### Requirement: The std client offers HTTP/1.1
`MsgraphClientStd` SHALL offer `http/1.1` through ALPN, as io-http's `HttpClientStd` does, unless `tls.rustls.alpn` names protocols, which then replace it, and its `Debug` SHALL show no credential.

#### Scenario: Default options
- GIVEN the default `MsgraphClientOptions`
- WHEN a `MsgraphClientStd` is built
- THEN its layer offers `http/1.1`

### Requirement: A request body is never logged
No coroutine SHALL log the body of a request it sends, whatever the level: not a mail (`msgraph_mail_send`), not a message, an event, a contact, a To Do task or list, a calendar, a mail folder or a contact folder it creates or updates, not an attachment (`msgraph_attachment_create`), not a batch call (`msgraph_batch`). A coroutine SHALL trace what identifies its request instead (the ids, the destination folder, the length of an attachment's content), and `msgraph_send` the length of the body. The `Debug` of `MsgraphBatchRequest`, which `msgraph_batch` traces, SHALL show its body as a byte count, never its content, and redact the values of io-http's `HTTP_SENSITIVE_HEADERS`, as the `Debug` of `MsgraphBatchResponse` redacts them. A response body MAY be traced (`out: ...`).

#### Scenario: Writes at trace level
- GIVEN a logger enabled at trace level
- WHEN every writing coroutine sends a body holding private text, and `msgraph_batch` a call whose body holds it and whose `Authorization` header holds a token
- THEN no line logged holds that text or that token, and neither does the `Debug` of the batch call

### Requirement: A write is never sent again
io-http's layer, which `MsgraphClientStd` runs, sends a safe request (a GET) once more on a new connection when a reused one fails before any byte of the response, and never a write: a POST, a PATCH, a PUT or a DELETE lost that way SHALL fail with the network error that lost it, written once, which `MsgraphClientError::http_send_error` finds. The docs of `MsgraphClient` and `MsgraphClientAsync` SHALL say so, and that its first attempt may have landed (a mail sent, a copy filed, a delete answered 404 when sent again).
