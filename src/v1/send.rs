//! The exchange every Microsoft Graph coroutine runs: [`msgraph_send`]
//! sends one authorized request with one io-http `HttpSend` and parses
//! the JSON response, or Graph's error envelope on failure;
//! [`msgraph_send_bytes`] does the same for the `$value` endpoints, whose
//! body is the raw content.
//!
//! A request is a [`MsgraphRequest`]: the HTTP request, its
//! `Authorization` and its JSON headers set. A redirect is never
//! followed: a 3xx fails with [`MsgraphSendError::UnexpectedRedirect`],
//! before the credential could reach another origin.
//!
//! Microsoft Graph reference:
//! <https://learn.microsoft.com/en-us/graph/api/overview>.

use core::{error::Error, fmt, time::Duration};

use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec::Vec,
};

use io_free::{io::Io, net::NetProfile, vocab::Yields};
use io_http::{
    coroutine::{HttpSend, HttpSendError, HttpSendParams, http_send, http_send_error},
    rfc3986::{
        path::{HttpUrlBuildError, http_url_build},
        query::HttpQuerySerializeError,
        redact::HttpUrlLog,
    },
    rfc9110::{
        request::HttpRequest,
        response::HttpResponse,
        send::{HTTP_DEFAULT_MAX_BODY_LEN, HttpRedirect},
    },
    rfc9112::send::Http11SendError,
};
use log::{debug, trace};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use url::Url;

/// Base URL of the Microsoft Graph API, version 1.0.
pub const MSGRAPH_API_BASE: &str = "https://graph.microsoft.com/v1.0/";

/// Base path segment addressing a mailbox owner: `me` as-is, any
/// other value as `users/{id}`.
///
/// Graph accepts an explicit user id or principal name under `users/`
/// but rejects `users/me`; only the bare `me` shortcut addresses the
/// authenticated user. An id [`path_segment`] refuses is refused here too.
pub fn user_path(user_id: &str) -> Result<String, MsgraphSendError> {
    if user_id == "me" {
        return Ok(String::from("me"));
    }

    Ok(format!("users/{}", path_segment(user_id)?))
}

/// Percent-encodes `raw` as one URL path segment, such as a folder or
/// message id.
///
/// The segment is encoded by [`http_url_build`], so a `/`, `?`, `#` or
/// `%` stays inside it rather than naming another resource. An empty, `.`
/// or `..` segment is refused, as is one holding a tab or a line break:
/// URL resolution would drop it, climb a level or strip those bytes.
pub fn path_segment(raw: &str) -> Result<String, MsgraphSendError> {
    let url = match http_url_build(MSGRAPH_API_BASE, [raw]) {
        Ok(url) => url,
        Err(HttpUrlBuildError::InvalidBaseUrl(err, _)) => return Err(err.into()),
        Err(HttpUrlBuildError::InvalidSegment(_)) => {
            let reason = format!("{raw:?} is not a valid path segment");
            return Err(MsgraphSendError::InvalidRequest(reason));
        }
    };

    let (_, segment) = url.path().rsplit_once('/').unwrap_or_default();

    Ok(segment.into())
}

/// Marker for endpoints that return an empty body (DELETE, sendMail,
/// send draft); deserialises from anything, including nothing.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct MsgraphNoResponse;

impl<'de> Deserialize<'de> for MsgraphNoResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let _ = serde::de::IgnoredAny::deserialize(deserializer)?;
        Ok(Self)
    }
}

/// Error returned by [`msgraph_send`], [`msgraph_send_bytes`] and every
/// coroutine built on them.
///
/// Its message and its [`fmt::Debug`] show a redirect URL as io-http's
/// `HttpUrlLog` does: its userinfo marked, its query values redacted, no
/// fragment. Its message says its own level only: the error it wraps is
/// returned by [`Error::source`], so a caller prints the whole cause by
/// walking the source chain.
pub enum MsgraphSendError {
    /// The HTTP exchange failed: the connection could not be opened
    /// ([`HttpSendError::Connect`]), it failed once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read; or
    /// the request was refused before any byte of it was sent, its URL
    /// naming a scheme other than `http` and `https` or no host
    /// ([`HttpSendError::is_refused`]).
    Send(HttpSendError),
    /// The JSON request body could not be serialized.
    SerializeRequest(serde_json::Error),
    /// The 2xx response body could not be deserialized.
    ParseResponse(serde_json::Error),
    /// The request URL could not be built.
    ParseUrl(url::ParseError),
    /// The request arguments were rejected before sending, or the
    /// request could not be serialized (a header value holding a line
    /// break, the token included), nothing written.
    InvalidRequest(String),
    /// The Graph API answered a non-2xx status.
    Api(Box<MsgraphApiError>),
    /// The server answered a redirect to this URL; redirects are never
    /// followed.
    UnexpectedRedirect(Url),
}

impl fmt::Display for MsgraphSendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(_) => write!(f, "Microsoft Graph HTTP request failed"),
            Self::SerializeRequest(_) => write!(f, "Microsoft Graph request serialization failed"),
            Self::ParseResponse(_) => write!(f, "Microsoft Graph response parsing failed"),
            Self::ParseUrl(_) => write!(f, "Microsoft Graph URL parsing failed"),
            Self::InvalidRequest(reason) => write!(f, "Invalid Microsoft Graph request: {reason}"),
            Self::Api(err) => err.fmt(f),
            Self::UnexpectedRedirect(url) => {
                let url = HttpUrlLog(url.as_str());
                write!(
                    f,
                    "Microsoft Graph server returned an unexpected redirect to {url}"
                )
            }
        }
    }
}

impl Error for MsgraphSendError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Send(err) => Some(err),
            Self::SerializeRequest(err) | Self::ParseResponse(err) => Some(err),
            Self::ParseUrl(err) => Some(err),
            Self::Api(err) => err.source(),
            Self::InvalidRequest(_) | Self::UnexpectedRedirect(_) => None,
        }
    }
}

impl fmt::Debug for MsgraphSendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(err) => f.debug_tuple("Send").field(err).finish(),
            Self::SerializeRequest(err) => f.debug_tuple("SerializeRequest").field(err).finish(),
            Self::ParseResponse(err) => f.debug_tuple("ParseResponse").field(err).finish(),
            Self::ParseUrl(err) => f.debug_tuple("ParseUrl").field(err).finish(),
            Self::InvalidRequest(reason) => f.debug_tuple("InvalidRequest").field(reason).finish(),
            Self::Api(err) => f.debug_tuple("Api").field(err).finish(),
            Self::UnexpectedRedirect(url) => {
                let url = HttpUrlLog(url.as_str());
                let url = format_args!("{url}");
                f.debug_tuple("UnexpectedRedirect").field(&url).finish()
            }
        }
    }
}

impl From<HttpSendError> for MsgraphSendError {
    fn from(err: HttpSendError) -> Self {
        match err {
            HttpSendError::Send(Http11SendError::InvalidRequest(err)) => {
                Self::InvalidRequest(err.to_string())
            }
            err => Self::Send(err),
        }
    }
}

impl From<MsgraphApiError> for MsgraphSendError {
    fn from(err: MsgraphApiError) -> Self {
        Self::Api(Box::new(err))
    }
}

impl From<url::ParseError> for MsgraphSendError {
    fn from(err: url::ParseError) -> Self {
        Self::ParseUrl(err)
    }
}

impl From<HttpQuerySerializeError> for MsgraphSendError {
    fn from(err: HttpQuerySerializeError) -> Self {
        Self::InvalidRequest(err.to_string())
    }
}

impl MsgraphSendError {
    /// The API error of a non-2xx answer, `None` for every other
    /// variant.
    pub fn api(&self) -> Option<&MsgraphApiError> {
        match self {
            Self::Api(err) => Some(err.as_ref()),
            _ => None,
        }
    }

    /// The HTTP exchange failure: the connection could not be opened
    /// ([`HttpSendError::Connect`]), failed once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for every other variant, and for a request refused before
    /// any byte of it was sent ([`HttpSendError::is_refused`]), which
    /// fails the same way when sent again: io-http's
    /// [`http_send_error`] over the source chain.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        http_send_error(self)
    }

    /// The HTTP status of an [`Api`](Self::Api) error, `None` for
    /// every other variant.
    pub fn status(&self) -> Option<u16> {
        self.api().map(|err| err.status)
    }

    /// How long the server asked to wait before a retry
    /// ([`MsgraphApiError::retry_after`]).
    pub fn retry_after(&self) -> Option<Duration> {
        self.api().and_then(|err| err.retry_after)
    }

    /// Whether Graph throttled the request
    /// ([`MsgraphApiError::is_throttled`]).
    pub fn is_throttled(&self) -> bool {
        self.api().is_some_and(MsgraphApiError::is_throttled)
    }

    /// Whether the request is worth sending again as it is
    /// ([`MsgraphApiError::is_retryable`]): a throttled one whatever its
    /// method, a transient 5xx on a safe method only, since a 5xx may come
    /// after the request was applied.
    pub fn is_retryable(&self) -> bool {
        self.api().is_some_and(MsgraphApiError::is_retryable)
    }
}

/// A non-2xx answer of the Graph API: its error envelope, and what its
/// headers tell a caller to do next.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct MsgraphApiError {
    /// The HTTP status of the response.
    pub status: u16,
    /// The error code of the Graph error envelope.
    pub code: String,
    /// The human-readable message of the Graph error envelope.
    pub message: String,
    /// The method of the refused request, uppercase.
    pub method: String,
    /// How long the server asked to wait before a retry: the
    /// `Retry-After` header in its seconds form, a date reading as none.
    pub retry_after: Option<Duration>,
    /// The `WWW-Authenticate` header, which carries the claims challenge
    /// of a 401 the next token request has to answer.
    pub www_authenticate: Option<String>,
    /// The id Graph gave the request, from the `request-id` header, else
    /// from the envelope.
    pub request_id: Option<String>,
}

impl MsgraphApiError {
    /// Reads a non-2xx answer: the error envelope of its body, falling
    /// back as [`parse_api_error`] does, and its headers.
    ///
    /// It does not tell the method of the request: the exchange fills it
    /// in.
    pub fn parse<'a>(
        status: u16,
        headers: impl IntoIterator<Item = (&'a str, &'a str)>,
        body: &[u8],
    ) -> Self {
        let envelope = serde_json::from_slice::<ErrorEnvelope>(body).ok();
        let (status, code, message) = parse_api_error(status, body);

        let mut err = Self {
            status,
            code,
            message,
            request_id: envelope
                .and_then(|envelope| envelope.error.inner_error)
                .and_then(|inner| inner.request_id),
            ..Default::default()
        };

        for (name, value) in headers {
            let value = value.trim();

            if name.eq_ignore_ascii_case("retry-after") {
                err.retry_after = value.parse().ok().map(Duration::from_secs);
            } else if name.eq_ignore_ascii_case("www-authenticate") {
                err.www_authenticate = Some(value.into());
            } else if name.eq_ignore_ascii_case("request-id") {
                err.request_id = Some(value.into());
            }
        }

        err
    }

    /// The API error of the non-2xx `response` to a `method` request.
    pub(crate) fn of(method: &str, response: &HttpResponse) -> Self {
        let headers = response.headers.iter();
        let headers = headers.map(|(name, value)| (name.as_str(), value.as_str()));

        let mut err = Self::parse(*response.status, headers, &response.body);
        err.method = method.into();

        err
    }

    /// Whether Graph throttled the request (429): it was not taken, so
    /// sending it again after [`retry_after`](Self::retry_after) is safe
    /// whatever its method.
    pub fn is_throttled(&self) -> bool {
        self.status == 429
    }

    /// Whether the request is worth sending again as it is: a throttled
    /// one whatever its method, or a transient 5xx (500, 502, 503, 504)
    /// on a safe method (GET, HEAD, OPTIONS, TRACE).
    ///
    /// A 5xx may come after the request was applied, so a write answered
    /// by one is not retryable here, a PUT and a DELETE included: a mail
    /// could be sent twice, a copy filed twice, and a delete that landed
    /// would fail as not found. An error read with no method (an inner
    /// answer of a batch, [`MsgraphBatchResponse::parse`]) is retryable
    /// only when throttled: the caller, who knows the method, decides.
    ///
    /// [`MsgraphBatchResponse::parse`]: crate::v1::rest::batch::MsgraphBatchResponse::parse
    pub fn is_retryable(&self) -> bool {
        let transient = matches!(self.status, 500 | 502 | 503 | 504);
        let safe = matches!(self.method.as_str(), "GET" | "HEAD" | "OPTIONS" | "TRACE");

        self.is_throttled() || (transient && safe)
    }
}

impl fmt::Display for MsgraphApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            status,
            code,
            message,
            ..
        } = self;

        write!(
            f,
            "Microsoft Graph API returned HTTP {status} ({code}): {message}"
        )
    }
}

impl Error for MsgraphApiError {}

/// Terminal value of every coroutine: the parsed response and its
/// headers.
#[derive(Clone, Debug)]
pub struct MsgraphSendOutput<T> {
    /// The parsed response body.
    pub response: T,
    /// The response headers, in order, names lowercased.
    pub headers: Vec<(String, String)>,
}

/// One authorized Microsoft Graph request, ready for [`msgraph_send`] or
/// [`msgraph_send_bytes`].
#[derive(Clone, Debug)]
pub struct MsgraphRequest {
    /// The HTTP request, its `Authorization` header set.
    pub request: HttpRequest,
}

impl MsgraphRequest {
    /// Builds a GET request for the given URL.
    pub fn get(http_auth: &SecretString, url: Url) -> Self {
        Self::with_method(http_auth, "GET", url, None, Vec::new())
    }

    /// Builds a DELETE request for the given URL.
    pub fn delete(http_auth: &SecretString, url: Url) -> Self {
        Self::with_method(http_auth, "DELETE", url, None, Vec::new())
    }

    /// Builds a POST request with a JSON body.
    pub fn post_json<B: Serialize>(
        http_auth: &SecretString,
        url: Url,
        body: &B,
    ) -> Result<Self, MsgraphSendError> {
        let body = serde_json::to_vec(body).map_err(MsgraphSendError::SerializeRequest)?;
        let json = Some("application/json");
        Ok(Self::with_method(http_auth, "POST", url, json, body))
    }

    /// Builds a PATCH request with a JSON body.
    pub fn patch_json<B: Serialize>(
        http_auth: &SecretString,
        url: Url,
        body: &B,
    ) -> Result<Self, MsgraphSendError> {
        let body = serde_json::to_vec(body).map_err(MsgraphSendError::SerializeRequest)?;
        let json = Some("application/json");
        Ok(Self::with_method(http_auth, "PATCH", url, json, body))
    }

    /// Builds a POST request with a text/plain body.
    pub fn post_text(http_auth: &SecretString, url: Url, body: Vec<u8>) -> Self {
        Self::with_method(http_auth, "POST", url, Some("text/plain"), body)
    }

    /// Builds a GET request for a `$value` endpoint, whose answer is the
    /// raw content rather than JSON: it asks no JSON, and goes through
    /// [`msgraph_send_bytes`].
    pub fn get_bytes(http_auth: &SecretString, url: Url) -> Self {
        let request = HttpRequest::get(url).header("Authorization", http_auth.expose_secret());
        Self { request }
    }

    /// Builds a request with an arbitrary method, content type and body,
    /// asking a JSON answer.
    pub fn with_method(
        http_auth: &SecretString,
        method: &str,
        url: Url,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> Self {
        let mut request = HttpRequest::get(url)
            .header("Accept", "application/json")
            .header("Authorization", http_auth.expose_secret())
            .body(body);

        if let Some(content_type) = content_type {
            request = request.header("Content-Type", content_type);
        }

        request.method = method.into();

        Self { request }
    }

    /// Adds a header to the request.
    pub fn header(mut self, name: impl ToString, value: impl ToString) -> Self {
        self.request = self.request.header(name, value);
        self
    }

    /// Asks Graph for at most `size` items per page of a paged
    /// collection (`Prefer: odata.maxpagesize={size}`).
    ///
    /// The preference rides on one request only: a caller following
    /// `@odata.nextLink` asks again on every page. Graph may serve
    /// fewer items than asked, and caps the size per endpoint.
    pub fn max_page_size(self, size: u32) -> Self {
        self.header("Prefer", format!("odata.maxpagesize={size}"))
    }

    /// Asks [`Self::max_page_size`] when `size` is given.
    pub(crate) fn max_page_size_opt(self, size: Option<u32>) -> Self {
        match size {
            Some(size) => self.max_page_size(size),
            None => self,
        }
    }
}

/// Sends `request` with one `HttpSend` and parses its JSON response into
/// `T`, an empty body reading as `null`.
///
/// A 3xx fails with [`MsgraphSendError::UnexpectedRedirect`], any other
/// non-2xx with [`MsgraphSendError::Api`]. The response body is bounded
/// by io-http's default, [`HTTP_DEFAULT_MAX_BODY_LEN`].
pub async fn msgraph_send<V, T>(
    io: Io<V>,
    request: MsgraphRequest,
) -> Result<MsgraphSendOutput<T>, MsgraphSendError>
where
    V: Yields<HttpSend>,
    T: DeserializeOwned,
{
    let response = msgraph_exchange(io, request, HTTP_DEFAULT_MAX_BODY_LEN).await?;

    let body = if response.body.is_empty() {
        b"null".as_slice()
    } else {
        response.body.as_slice()
    };

    let response = MsgraphSendOutput {
        response: serde_json::from_slice(body).map_err(MsgraphSendError::ParseResponse)?,
        headers: response.headers,
    };

    Ok(response)
}

/// Sends `request` with one `HttpSend` and gives its body as it came,
/// bounded by `max_body_len`: the raw content of a `$value` endpoint.
///
/// A 3xx fails with [`MsgraphSendError::UnexpectedRedirect`], any other
/// non-2xx with [`MsgraphSendError::Api`], a body over `max_body_len`
/// with `Send(Send(BodyTooLarge))`.
pub async fn msgraph_send_bytes<V: Yields<HttpSend>>(
    io: Io<V>,
    request: MsgraphRequest,
    max_body_len: usize,
) -> Result<MsgraphSendOutput<Vec<u8>>, MsgraphSendError> {
    let response = msgraph_exchange(io, request, max_body_len).await?;

    let response = MsgraphSendOutput {
        response: response.body,
        headers: response.headers,
    };

    Ok(response)
}

/// Sends `request` and gives its 2xx response.
async fn msgraph_exchange<V: Yields<HttpSend>>(
    io: Io<V>,
    request: MsgraphRequest,
    max_body_len: usize,
) -> Result<HttpResponse, MsgraphSendError> {
    let MsgraphRequest { request } = request;
    let url = request.url.clone();
    let method = request.method.clone();

    debug!("send microsoft graph request");
    trace!("method: {method}");
    trace!("url: {}", HttpUrlLog(url.as_str()));
    trace!("body len: {}", request.body.len());

    let params = HttpSendParams {
        request,
        profile: NetProfile::default(),
        max_body_len,
    };

    let response = http_send(io, params).await?;

    if let Some(redirect) = HttpRedirect::from_response(&url, &response) {
        return Err(MsgraphSendError::UnexpectedRedirect(redirect.url));
    }

    if !response.status.is_success() {
        return Err(MsgraphApiError::of(&method, &response).into());
    }

    debug!("microsoft graph request answered");
    trace!("status: {}", *response.status);

    Ok(response)
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: Option<String>,
    message: Option<String>,
    #[serde(rename = "innerError", alias = "innererror")]
    inner_error: Option<InnerError>,
}

#[derive(Debug, Deserialize)]
struct InnerError {
    #[serde(rename = "request-id")]
    request_id: Option<String>,
}

/// Parse a Microsoft Graph error envelope into its
/// `(http_status, code, message)` triple.
///
/// The envelope is `{ "error": { "code", "message" } }`; when the body
/// is not that JSON shape the raw body text becomes the message, and
/// empty or missing parts fall back to `unknown` markers.
pub fn parse_api_error(http_status: u16, body: &[u8]) -> (u16, String, String) {
    if let Ok(envelope) = serde_json::from_slice::<ErrorEnvelope>(body) {
        let code = envelope
            .error
            .code
            .filter(|code| !code.trim().is_empty())
            .unwrap_or_else(|| String::from("unknown"));
        let message = envelope
            .error
            .message
            .filter(|message| !message.trim().is_empty())
            .unwrap_or_else(|| String::from("unknown Microsoft Graph API error"));
        return (http_status, code, message);
    }

    let message = String::from_utf8_lossy(body).trim().to_string();

    if message.is_empty() {
        (
            http_status,
            String::from("unknown"),
            String::from("unknown Microsoft Graph API error"),
        )
    } else {
        (http_status, String::from("unknown"), message)
    }
}

#[cfg(test)]
mod tests {
    use core::error::Error;

    use alloc::{format, string::ToString, vec};

    use io_free::{io::Io, net::NetError};
    use io_http::{
        coroutine::{Http, HttpSendError, HttpYield},
        rfc3986::query::{HttpQuerySerializeError, http_query_serialize},
        rfc9110::{request::HttpRequestError, send::HTTP_DEFAULT_MAX_BODY_LEN},
        rfc9112::send::Http11SendError,
    };
    use secrecy::SecretString;
    use serde::Serialize;
    use serde_json::Value;
    use url::Url;

    use crate::{
        script::*,
        v1::send::{
            MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, msgraph_send, msgraph_send_bytes,
            path_segment, user_path,
        },
    };

    const IO: Io<Http> = Io::new();

    fn request() -> MsgraphRequest {
        let url = Url::parse("https://graph.microsoft.com/v1.0/me").unwrap();
        MsgraphRequest::get(&SecretString::from("Bearer t"), url)
    }

    #[test]
    fn a_path_segment_keeps_a_graph_id_and_encodes_separators() {
        let id = "AAMkAGI2T-_x=";
        assert_eq!(path_segment(id).unwrap(), id);
        assert_eq!(path_segment("A/B?c#d e%").unwrap(), "A%2FB%3Fc%23d%20e%25");
        assert_eq!(path_segment("Envoyés").unwrap(), "Envoy%C3%A9s");
        assert_eq!(
            user_path("a b@example.org").unwrap(),
            "users/a%20b@example.org"
        );
        assert_eq!(user_path("me").unwrap(), "me");
    }

    #[test]
    fn a_path_segment_refuses_what_url_resolution_drops() {
        for raw in ["", ".", "..", ".\t.", "a\nb"] {
            let err = path_segment(raw).unwrap_err();
            assert!(matches!(err, MsgraphSendError::InvalidRequest(_)));

            let err = user_path(raw).unwrap_err();
            assert!(matches!(err, MsgraphSendError::InvalidRequest(_)));
        }
    }

    /// The URL is built as a listing builds it: no request goes out
    /// without its parameters, and the cause is said once.
    #[test]
    fn a_parameter_the_serializer_refuses_fails_the_call() {
        #[derive(Serialize)]
        struct Nested {
            top: u32,
        }

        #[derive(Serialize)]
        struct Params {
            #[serde(rename = "$top")]
            top: Option<u32>,
            nested: Nested,
        }

        let build = |params: &Params| -> Result<Url, MsgraphSendError> {
            let mut url = Url::parse(MSGRAPH_API_BASE)?.join("me/mailFolders")?;
            url.query_pairs_mut()
                .extend_pairs(http_query_serialize(params)?);

            Ok(url)
        };

        let params = Params {
            top: Some(10),
            nested: Nested { top: 1 },
        };
        let err = build(&params).unwrap_err();
        let cause = HttpQuerySerializeError::UnsupportedShape;

        assert!(
            matches!(err, MsgraphSendError::InvalidRequest(_)),
            "{err:?}"
        );
        assert_eq!(
            err.to_string(),
            format!("Invalid Microsoft Graph request: {cause}")
        );
        assert!(err.source().is_none());
    }

    #[test]
    fn a_request_asks_one_send_with_the_default_bounds() {
        let run = script(msgraph_send::<_, Value>(IO, request()), vec![ok(b"{}")]);
        run.output.as_ref().unwrap();

        let [HttpYield::Send(ask)] = &run.asked[..] else {
            panic!("expected one send");
        };
        assert_eq!(ask.max_body_len, HTTP_DEFAULT_MAX_BODY_LEN);
        assert_eq!(ask.profile, Default::default());
        assert_eq!(ask.request.method, "GET");

        let wire = run.wire();
        assert!(wire.starts_with("GET /v1.0/me HTTP/1.1\r\n"), "{wire}");
        assert!(wire.contains("host: graph.microsoft.com\r\n"), "{wire}");
        assert!(wire.contains("Authorization: Bearer t\r\n"), "{wire}");
        assert!(wire.contains("Accept: application/json\r\n"), "{wire}");
    }

    #[test]
    fn a_redirect_fails_with_its_url_kept_out_of_the_message() {
        let location = "https://alice:hunter2@other.example.com/v1.0/me?token=s3cr3t";
        let reply = send_with(302, &[("Location", location)]);
        let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);

        let err = run.output.unwrap_err();

        for shown in [err.to_string(), format!("{err:?}")] {
            assert!(!shown.contains("hunter2"), "{shown}");
            assert!(!shown.contains("s3cr3t"), "{shown}");
            assert!(
                shown.contains("https://[REDACTED]@other.example.com/v1.0/me?token=[REDACTED]")
            );
        }

        assert!(matches!(
            err,
            MsgraphSendError::UnexpectedRedirect(url) if url.as_str() == location
        ));
    }

    #[test]
    fn a_redirect_without_a_location_reads_as_an_api_error() {
        let reply = send_with(302, &[]);
        let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);
        assert_eq!(run.output.unwrap_err().status(), Some(302));
    }

    #[test]
    fn a_host_failure_is_a_send_error() {
        let reply = fail(HttpSendError::Net(NetError::Interrupted));
        let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);

        let err = run.output.unwrap_err();
        assert!(matches!(
            err.http_send_error(),
            Some(HttpSendError::Net(NetError::Interrupted))
        ));
    }

    #[test]
    fn a_request_the_host_cannot_serialise_is_invalid() {
        let err = HttpRequestError::InvalidHeaderValue("Authorization".into());
        let reply = fail(HttpSendError::Send(Http11SendError::InvalidRequest(err)));
        let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);
        assert!(matches!(
            run.output.unwrap_err(),
            MsgraphSendError::InvalidRequest(_)
        ));
    }

    #[test]
    fn a_raw_body_is_bounded_by_its_caller() {
        let request =
            MsgraphRequest::get_bytes(&SecretString::from("Bearer t"), request().request.url);
        let run = script(msgraph_send_bytes(IO, request, 7), vec![ok(b"raw")]);
        assert_eq!(run.output.as_ref().unwrap().response, b"raw");

        let [HttpYield::Send(ask)] = &run.asked[..] else {
            panic!("expected one send");
        };
        assert_eq!(ask.max_body_len, 7);
        let accept = ask.request.headers.iter().any(|(name, _)| name == "Accept");
        assert!(!accept);
    }
}
