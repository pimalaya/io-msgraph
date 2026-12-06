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
A throttled answer (429) SHALL read as retryable whatever the method. A 500, 502, 503 or 504 SHALL read as retryable for a GET, a HEAD, a PUT or a DELETE only, a POST or a PATCH possibly having been applied.

### Requirement: A request that cannot be serialised is refused unsent
A request whose method or header name is not a token, or whose header value holds a CR, a LF or a NUL, the access token included, SHALL be refused by the host serialising it before anything is written: io-http's layer fails it with `Send(InvalidRequest)` before connecting, which the exchange SHALL return as `InvalidRequest`, the refusal not holding the header value.

#### Scenario: A token holding a line break
- GIVEN the token `test-token\r\nX-Injected: 1`
- WHEN `msgraph_user_get` runs over io-http's layer
- THEN it completes with `InvalidRequest`, its message without `X-Injected`, and nothing is written

### Requirement: A response carries its headers
A 2xx answer SHALL complete with the response headers, in order, names lowercased, beside the parsed body.

### Requirement: A redirect is never followed
A 3xx answer that redirects (301, 302, 303, 307, 308 with a location, `HttpRedirect::from_response`) SHALL fail with `UnexpectedRedirect` carrying the URL it points to, the credential sent nowhere else; a 3xx with no usable location SHALL read as an API error of its status.

#### Scenario: A redirect to another host
- GIVEN an answer `302` to `https://alice:hunter2@other.example.com/v1.0/me?token=s3cr3t`
- WHEN `msgraph_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, whose message and `Debug` show `https://[REDACTED]@other.example.com/v1.0/me?token=[REDACTED]`
