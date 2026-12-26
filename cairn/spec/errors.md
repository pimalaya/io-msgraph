---
cairn: spec
capability: errors
status: current
---

# API errors

What an exchange tells its caller beside the parsed body: the error of a non-2xx answer and the headers of a 2xx one. This file grows by accretion: it states the requirements changes have touched so far, the src/v1/send.rs header holding the rest.

### Requirement: An API error carries what the answer asks of the caller
A non-2xx answer SHALL complete as an API error holding the status, the code and the message of Graph's error envelope, the method of the request, the delay of a `Retry-After` header given in seconds (a date reading as none), the `WWW-Authenticate` header and the request id (the `request-id` header, else the one of the envelope). An error read from a batch item SHALL hold the headers of that item and no method. Neither SHALL tell whether the connection can be reused: connections are the host's.

### Requirement: A request is retryable only where a repeat is safe
A throttled answer (429) SHALL read as retryable whatever the method. A 500, 502, 503 or 504 SHALL read as retryable for a safe method only (a GET, a HEAD, an OPTIONS or a TRACE): a 5xx may come after the request was applied, so a POST, a PATCH, a PUT or a DELETE answered by one SHALL NOT, a mail possibly sent twice, a copy filed twice, a landed delete failing as not found. An error read with no method (an inner answer of a batch) SHALL read as retryable only when throttled.

#### Scenario: A delete answered 503
- GIVEN `msgraph_mail_folder_delete` answered `503 Service Unavailable`
- WHEN its error is asked `is_retryable`
- THEN it answers false, where the listing answered the same reads true

### Requirement: A request that cannot be serialised is refused unsent
A request whose method or header name is not a token, or whose header value holds a CR, a LF or a NUL, the access token included, SHALL be refused by the host serialising it before anything is written: io-http's layer fails it with `Send(InvalidRequest)` before connecting, which the exchange SHALL return as `InvalidRequest`, the refusal not holding the header value.

#### Scenario: A token holding a line break
- GIVEN the token `test-token\r\nX-Injected: 1`
- WHEN `msgraph_user_get` runs over io-http's layer
- THEN it completes with `InvalidRequest`, its message without `X-Injected`, and nothing is written

### Requirement: Query parameters are written whole or the request is refused
Query parameters SHALL be flattened by io-http's `http_query_serialize` (`io_http::rfc3986::query`, the family's one serializer, which `client` turns on through `io-http/serde`): the crate SHALL hold no serializer of its own. It fails with `HttpQuerySerializeError` on a value it cannot flatten (anything but a flat struct of scalars, options and sequences), returning none of the pairs gathered before the failure. A coroutine taking a params struct SHALL return that failure as `MsgraphSendError::InvalidRequest`, whose message holds the cause once and which returns no source, and SHALL NOT ask the request without its parameters. No params struct of the crate can hold such a value today: each field is an `Option` of a `u32`, a `&str` or a `bool`.

#### Scenario: A params struct holding a nested struct
- GIVEN a params struct with a `$top` field and a nested struct field
- WHEN a URL is built as a listing builds it, `http_query_serialize` under `?`
- THEN it fails with `InvalidRequest` reading "Invalid Microsoft Graph request: HTTP serialize query failed: parameters must be a flat struct of scalars and sequences", with no source, rather than giving a URL with an empty query

### Requirement: A response carries its headers
A 2xx answer SHALL complete with the response headers, in order, names lowercased, beside the parsed body.

### Requirement: A redirect is never followed
A 3xx answer that redirects (301, 302, 303, 307, 308 with a location, `HttpRedirect::from_response`) SHALL fail with `UnexpectedRedirect` carrying the URL it points to, the credential sent nowhere else; a 3xx with no usable location SHALL read as an API error of its status.

#### Scenario: A redirect to another host
- GIVEN an answer `302` to `https://alice:hunter2@other.example.com/v1.0/me?token=s3cr3t`
- WHEN `msgraph_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, whose message and `Debug` show `https://[REDACTED]@other.example.com/v1.0/me?token=[REDACTED]`

### Requirement: An error message says its own level once
Every error SHALL be written by hand, with its own `Display` and `Error`, and no derive crate. A `Display` SHALL never print the error it wraps, which `source()` alone returns, so that a chain walked through `source()` says each level once; a variant holding only a cause opaque to the caller (the reason of `InvalidRequest`) MAY print it. A transparent variant (`MsgraphSendError::Api`) SHALL show its inner error's message and hand on its inner error's source.

#### Scenario: A connection that could not open
- GIVEN `MsgraphSendError::Send` holding io-http's `HttpSendError::Connect`
- WHEN its chain is walked through `source()`
- THEN it reads "Microsoft Graph HTTP request failed", then io-http's message, the first not repeating the second

### Requirement: The parser's own error names no type in the API
The `Parse` variant of `MsgraphContactVcardError`, `MsgraphEventIcalError` and `MsgraphTodoTaskIcalError` SHALL hold the error of ical-rs or vcard-rs as `Box<dyn Error + Send + Sync>`, its message still printed, so that a breaking release of the parser is not one of this crate.
