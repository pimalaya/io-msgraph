---
cairn: delta
change: coroutine-v2
---

## ADDED Requirements

### Requirement: Every operation is an async fn asking HttpSend
Every coroutine SHALL be a plain `async fn` on io-free, named after master's struct in snake case (`MsgraphMailFolderGet` gives `msgraph_mail_folder_get`, a second constructor its own suffix, `_from_link` or `_with_params`), taking `Io<V>` then the arguments of master's constructor, a coroutine master let ask a page size taking `max_page_size: Option<u32>` last, and SHALL bound its vocabulary by `Yields<HttpSend>` only, so that a host answers it with io-http's layer or with an HTTP stack of its own. Every request SHALL go through one exchange, `msgraph_send` (JSON) or `msgraph_send_bytes` (a `$value` body), each asking exactly one `HttpSend` with the default `NetProfile`; a coroutine refusing its arguments SHALL ask nothing. No output SHALL carry `keep_alive`: connections are the host's.

#### Scenario: A platform HTTP stack
- GIVEN a host answering `HttpSend` with its own stack
- WHEN `msgraph_user_get` runs for `me`
- THEN the host receives one `GET /v1.0/me` and the coroutine completes with the user it answered, no network request asked

#### Scenario: An id refused before anything is asked
- GIVEN the user id `..`
- WHEN `msgraph_user_get` runs
- THEN it completes with `InvalidRequest` and no request is asked

### Requirement: The client trait pair runs coroutines over Http
`MsgraphClient` and `MsgraphClientAsync` SHALL each require `run`, running a coroutine over io-http's `Http` vocabulary, `http_auth` and `user_id`, and SHALL give every operation of master's `MsgraphClientStd` as a default over them, from one list expanded twice, plus `send`, running `msgraph_send` on a `MsgraphRequest` the caller built; the async twin's futures SHALL be `Send`. `MsgraphClientError::http_send_error` and `MsgraphSendError::http_send_error` SHALL give the HTTP exchange failure an error comes from (`Connect`, `Net`, or a `Send` reading the response), the first walking its source chain, `None` for a failure of Graph's own and `None` for a request refused before any byte of it was sent (`HttpSendError::is_refused`: an unsupported scheme, a URL with no host, a head that cannot be serialised), as io-jmap and io-gmail give it.

#### Scenario: An operation addresses the mailbox owner
- GIVEN a client whose user id is `alice@example.org`
- WHEN `mail_folder_get("inbox")` runs
- THEN the request goes to `/v1.0/users/alice@example.org/mailFolders/inbox` with the client's bearer token

#### Scenario: A request refused before it was sent
- GIVEN a request to an `ftp://` URL, or one whose method is `GE T`
- WHEN io-http's layer refuses it before opening any connection
- THEN `http_send_error` gives `None`, on the `MsgraphSendError` as on the `MsgraphClientError` it converts to

### Requirement: The std client keeps one connection per origin
`MsgraphClientStd` SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, opened at the first request and reopened once the server closed it, a read, a connect, a TLS handshake and a write waiting `read_timeout` at most (30 s by default, what master's stream waited). Building it SHALL open nothing. The crate SHALL pick no TLS provider.

### Requirement: Secrets stay out of logs, messages and Debug
The library SHALL log a request URL, and a link Graph issued, as its scheme, host and path only, never its userinfo, query or fragment, a paging or delta link carrying its token in its query. The message and the `Debug` of `MsgraphSendError::UnexpectedRedirect` SHALL show its URL the same way, and so SHALL the `Debug` of `MsgraphPage` its `next_link` and `delta_link`, the `Debug` of `MsgraphBatchRequest` its `url`, and the `Debug` of `MsgraphBatchResponse` the `@odata.nextLink` and `@odata.deltaLink` of its body, so that neither `trace!("out: ..")` nor a caller printing an output shows a token.

#### Scenario: A delta link carrying its token
- GIVEN the bearer token `hunter2` and the link `https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=s3cr3t`
- WHEN `msgraph_messages_delta_from_link` and `msgraph_page_get` run with trace logging on
- THEN a record shows `https://graph.microsoft.com/v1.0/me/messages/delta`, and no record holds `hunter2` or `s3cr3t`

#### Scenario: A page answering both links
- GIVEN a delta page answering an `@odata.nextLink` holding `$skiptoken=n3xtt0ken` and an `@odata.deltaLink` holding `$deltatoken=d3ltat0ken`, and a batch whose request URL holds `$skiptoken=b4tcht0ken` and whose inner response answers a next link holding `inn3rt0ken`
- WHEN `msgraph_messages_delta_from_link`, `msgraph_page_get` and `msgraph_batch` run with trace logging on, and the caller prints the delta output with `Debug`
- THEN no record and no `Debug` holds any of the four tokens, and the `Debug` shows `https://graph.microsoft.com/v1.0/me/messages/delta`

### Requirement: A redirect is never followed
A 3xx answer that redirects (301, 302, 303, 307, 308 with a location, `HttpRedirect::from_response`) SHALL fail with `UnexpectedRedirect` carrying the URL it points to, the credential sent nowhere else; a 3xx with no usable location SHALL read as an API error of its status.

#### Scenario: A redirect to another host
- GIVEN an answer `302` to `https://alice:hunter2@other.example.com/v1.0/me?token=s3cr3t`
- WHEN `msgraph_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, whose message and `Debug` show `https://other.example.com/v1.0/me` only

### Requirement: A raw download is bounded
`msgraph_message_get_raw` and `msgraph_attachment_get_raw` SHALL ask their exchange with io-http's default body bound, 256 MiB (`HTTP_DEFAULT_MAX_BODY_LEN`), the bound master's exchange applied, the body held whole; `msgraph_send_bytes` SHALL take the bound of its caller as `max_body_len`.

## MODIFIED Requirements

Every requirement of the current spec naming a coroutine struct or its constructor names its function after this change (`MsgraphPageGet` reads `msgraph_page_get`, `from_link` reads the `_from_link` functions), its behaviour unchanged unless a block below says otherwise; `MsgraphClientStd::foo` reads `MsgraphClient::foo`, and `MsgraphClientStdError` reads `MsgraphClientError`.

### Requirement: An API error carries what the answer asks of the caller
A non-2xx answer SHALL complete as an API error holding the status, the code and the message of Graph's error envelope, the method of the request, the delay of a `Retry-After` header given in seconds (a date reading as none), the `WWW-Authenticate` header and the request id (the `request-id` header, else the one of the envelope). An error read from a batch item SHALL hold the headers of that item and no method. Neither SHALL tell whether the connection can be reused: connections are the host's.

### Requirement: A request that cannot be serialised is refused unsent
A request whose method or header name is not a token, or whose header value holds a CR, a LF or a NUL, the access token included, SHALL be refused by the host serialising it before anything is written: io-http's layer fails it with `Send(InvalidRequest)` before connecting, which the exchange SHALL return as `InvalidRequest`, the refusal not holding the header value.

#### Scenario: A token holding a line break
- GIVEN the token `test-token\r\nX-Injected: 1`
- WHEN `msgraph_user_get` runs over io-http's layer
- THEN it completes with `InvalidRequest`, its message without `X-Injected`, and nothing is written

### Requirement: A response carries its headers
A 2xx answer SHALL complete with the response headers, in order, names lowercased, beside the parsed body.

## REMOVED Requirements

None: the `MsgraphCoroutine` contract, `msgraph_try!`, `MsgraphStream`, `set_stream`, the stream-taking `MsgraphClientStd::new` and `MsgraphClientStd::connect` were never requirements of their own; they go with the blocks above.
