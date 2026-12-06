---
cairn: delta
change: pre-merge-review
---

## ADDED Requirements

### Requirement: An error message says its own level once (errors)
Every error SHALL be written by hand, with its own `Display` and `Error`, and no derive crate. A `Display` SHALL never print the error it wraps, which `source()` alone returns, so that a chain walked through `source()` says each level once; a variant holding only a cause opaque to the caller (the reason of `InvalidRequest`) MAY print it. A transparent variant (`MsgraphSendError::Api`, both variants of `MsgraphClientError`) SHALL show its inner error's message and hand on its inner error's source.

#### Scenario: A connection that could not open
- GIVEN `MsgraphSendError::Send` holding io-http's `HttpSendError::Connect`
- WHEN its chain is walked through `source()`
- THEN it reads "Microsoft Graph HTTP request failed", then io-http's message, the first not repeating the second

### Requirement: A request body is never logged (client)
No coroutine SHALL log the body of a request it sends, whatever the level: not a mail (`msgraph_mail_send`), not a message, an event, a contact, a To Do task or list, a calendar, a mail folder or a contact folder it creates or updates, not an attachment (`msgraph_attachment_create`), not a batch call (`msgraph_batch`). A coroutine SHALL trace what identifies its request instead (the ids, the destination folder, the length of an attachment's content), and `msgraph_send` the length of the body. The `Debug` of `MsgraphBatchRequest`, which `msgraph_batch` traces, SHALL show its body as a byte count, never its content, and redact the values of io-http's `HTTP_SENSITIVE_HEADERS`, as the `Debug` of `MsgraphBatchResponse` redacts them. A response body MAY be traced (`out: ...`).

#### Scenario: Writes at trace level
- GIVEN a logger enabled at trace level
- WHEN every writing coroutine sends a body holding private text, and `msgraph_batch` a call whose body holds it and whose `Authorization` header holds a token
- THEN no line logged holds that text or that token, and neither does the `Debug` of the batch call

### Requirement: A write is never sent again (client)
io-http's layer, which `MsgraphClientStd` runs, sends a safe request (a GET) once more on a new connection when a reused one fails before any byte of the response, and never a write: a POST, a PATCH, a PUT or a DELETE lost that way SHALL fail with the network error that lost it, written once, which `MsgraphClientError::http_send_error` finds. The docs of `MsgraphClient` and `MsgraphClientAsync` SHALL say so, and that its first attempt may have landed (a mail sent, a copy filed, a delete answered 404 when sent again).

## MODIFIED Requirements

### Requirement: A request is retryable only where a repeat is safe (errors)
A throttled answer (429) SHALL read as retryable whatever the method. A 500, 502, 503 or 504 SHALL read as retryable for a safe method only (a GET, a HEAD, an OPTIONS or a TRACE): a 5xx may come after the request was applied, so a POST, a PATCH, a PUT or a DELETE answered by one SHALL NOT, a mail possibly sent twice, a copy filed twice, a landed delete failing as not found. An error read with no method (an inner answer of a batch) SHALL read as retryable only when throttled.

#### Scenario: A delete answered 503
- GIVEN `msgraph_mail_folder_delete` answered `503 Service Unavailable`
- WHEN its error is asked `is_retryable`
- THEN it answers false, where the listing answered the same reads true

### Requirement: The client trait pair runs coroutines over Http (client)
`MsgraphClient` and `MsgraphClientAsync`, `MsgraphClientError` and `IO` SHALL build under the `client` feature with no std; `MsgraphClientStd` and `MsgraphClientStdOptions` under `std`. The pair SHALL each require `run`, running a coroutine over io-http's `Http` vocabulary, `http_auth` (the whole `Authorization` header value, a `SecretString`) and `user_id`, and SHALL give the operations as defaults over them, named Target_Verb after their coroutine (`user_get` runs `msgraph_user_get`), from one list expanded twice (`msgraph_client_methods!`), plus `raw`, running `msgraph_send` on a `MsgraphRequest` the caller built; the async twin's futures SHALL be `Send`. `MsgraphClientError::http_send_error` and `MsgraphSendError::http_send_error` SHALL give the HTTP exchange failure an error comes from (`Connect`, `Net`, or a `Send` reading the response), both walking the source chain with io-http's `http_send_error`, `None` for a failure of Graph's own and `None` for a request refused before any byte of it was sent (`HttpSendError::is_refused`: an unsupported scheme, a URL with no host, a head that cannot be serialised).

### Requirement: The std client keeps one connection per origin (client)
`MsgraphClientStd` SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, opened at the first request and reopened once the server closed it, a read, a connect, a TLS handshake and a write waiting `read_timeout` at most (60 s by default, io-http's `HTTP_READ_TIMEOUT`, the family's deadline). `MsgraphClientStd::new` SHALL take the header value as a `SecretString` and `MsgraphClientStdOptions`. Building it SHALL open nothing. The crate SHALL pick no TLS provider.

## REMOVED Requirements
