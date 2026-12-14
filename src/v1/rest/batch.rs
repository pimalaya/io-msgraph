//! # JSON batching
//!
//! Combine several Microsoft Graph requests into one HTTP call (`POST
//! /$batch`).
//!
//! <https://learn.microsoft.com/en-us/graph/json-batching>

use core::fmt;

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};

use base64_codec::codec::Base64Codec;
use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend, rfc3986::redact::HttpUrlLog, rfc9110::headers::HTTP_SENSITIVE_HEADERS,
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::{
    Deserialize, Serialize,
    de::{DeserializeOwned, Error as _},
};
use serde_json::Value;
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphApiError, MsgraphRequest, MsgraphSendError, MsgraphSendOutput,
    msgraph_send,
};

/// Maximum number of requests Graph accepts in one batch.
pub const MSGRAPH_BATCH_MAX_REQUESTS: usize = 20;

/// The keys of the OData links a page body carries.
const MSGRAPH_LINK_KEYS: [&str; 2] = ["@odata.nextLink", "@odata.deltaLink"];

/// One request of a batch.
///
/// Its [`Debug`](fmt::Debug) shows the URL without its query, which may
/// carry a paging token, the values of its credential headers redacted,
/// and its body as a byte count, never its content.
#[derive(Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MsgraphBatchRequest {
    /// The id correlating the request with its response, unique within
    /// the batch.
    pub id: String,
    /// The HTTP method.
    pub method: String,
    /// The URL relative to the API version, such as
    /// `/me/mailFolders/inbox`.
    pub url: String,
    /// The request headers, `Content-Type` being required with a body.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// The JSON request body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
    /// The ids of the requests this one runs after.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
}

impl fmt::Debug for MsgraphBatchRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsgraphBatchRequest")
            .field("id", &self.id)
            .field("method", &self.method)
            .field("url", &HttpUrlLog(&self.url))
            .field("headers", &MsgraphBatchHeadersLog(&self.headers))
            .field("body", &self.body.as_ref().map(MsgraphBatchBodyLen))
            .field("depends_on", &self.depends_on)
            .finish()
    }
}

/// Debug view of the headers of a batch call or answer, the values of
/// io-http's [`HTTP_SENSITIVE_HEADERS`] redacted.
struct MsgraphBatchHeadersLog<'a>(&'a BTreeMap<String, String>);

impl fmt::Debug for MsgraphBatchHeadersLog<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers = self.0.iter().map(|(name, value)| {
            let sensitive = HTTP_SENSITIVE_HEADERS
                .iter()
                .any(|sensitive| name.eq_ignore_ascii_case(sensitive));
            let value = if sensitive { "[REDACTED]" } else { value };
            (name, value)
        });

        f.debug_map().entries(headers).finish()
    }
}

/// Debug view of the body of a batch call: its length once serialized,
/// never its content, as io-http shows the body of a request.
struct MsgraphBatchBodyLen<'a>(&'a Value);

impl fmt::Debug for MsgraphBatchBodyLen<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let len = serde_json::to_vec(self.0).map_or(0, |body| body.len());
        write!(f, "[{len} bytes]")
    }
}

/// One response of a batch.
///
/// Its [`Debug`](fmt::Debug) shows the links of a page body without their
/// query, which carries the paging or delta token Graph issued, and the
/// values of its credential headers redacted.
#[derive(Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphBatchResponse {
    /// The id of the request this response answers.
    pub id: String,
    /// The HTTP status of the response.
    pub status: u16,
    /// The response headers.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// The JSON response body, or the error envelope on failure.
    #[serde(default)]
    pub body: Option<Value>,
}

impl MsgraphBatchResponse {
    /// Parses the body of a 2xx response into `T`, or turns any other
    /// status into [`MsgraphSendError::Api`].
    ///
    /// The error holds the headers of the response and no method, the
    /// request being the caller's.
    pub fn parse<T: DeserializeOwned>(self) -> Result<T, MsgraphSendError> {
        let body = self.body.unwrap_or(Value::Null);

        if (200..300).contains(&self.status) {
            return serde_json::from_value(body).map_err(MsgraphSendError::ParseResponse);
        }

        let body = serde_json::to_vec(&body).unwrap_or_default();
        let headers = self.headers.iter();
        let headers = headers.map(|(name, value)| (name.as_str(), value.as_str()));

        Err(MsgraphApiError::parse(self.status, headers, &body).into())
    }

    /// Decodes the body of a 2xx response answered as a JSON string
    /// holding base64, or turns any other status into
    /// [`MsgraphSendError::Api`]. A missing body reads as empty.
    ///
    /// Line breaks, blanks and missing padding are accepted, any other byte
    /// outside the alphabet fails with [`MsgraphSendError::ParseResponse`].
    ///
    /// Graph encodes that way an inner body that is not JSON, such as
    /// the MIME message of a `$value` request. The documentation only
    /// shows JSON bodies, the encoding is community-observed:
    /// <https://learn.microsoft.com/en-us/graph/json-batching>.
    pub fn bytes(self) -> Result<Vec<u8>, MsgraphSendError> {
        let Some(encoded) = self.parse::<Option<String>>()? else {
            return Ok(Vec::new());
        };

        let mut decoded = Vec::new();

        if !Base64Codec::default().decode_vec(encoded.as_bytes(), &mut decoded) {
            let err = serde_json::Error::custom("Graph batch body is not base64");
            return Err(MsgraphSendError::ParseResponse(err));
        }

        Ok(decoded)
    }

    /// Returns the delay of the `Retry-After` header in seconds, `None`
    /// when absent or given as an HTTP date (RFC 9110 §10.2.3).
    ///
    /// Graph sends it on a throttled (429) inner response.
    pub fn retry_after(&self) -> Option<u64> {
        self.headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .and_then(|(_, value)| value.trim().parse().ok())
    }
}

impl fmt::Debug for MsgraphBatchResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsgraphBatchResponse")
            .field("id", &self.id)
            .field("status", &self.status)
            .field("headers", &MsgraphBatchHeadersLog(&self.headers))
            .field("body", &self.body.as_ref().map(MsgraphBatchBodyLog))
            .finish()
    }
}

/// Debug view of an inner response body: the links of a page it holds
/// shown as [`HttpUrlLog`] shows them, without the token in their
/// query.
struct MsgraphBatchBodyLog<'a>(&'a Value);

impl fmt::Debug for MsgraphBatchBodyLog<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Value::Object(object) = self.0 else {
            return fmt::Debug::fmt(self.0, f);
        };

        if !MSGRAPH_LINK_KEYS
            .iter()
            .any(|key| object.contains_key(*key))
        {
            return fmt::Debug::fmt(self.0, f);
        }

        let mut object = object.clone();

        for key in MSGRAPH_LINK_KEYS {
            if let Some(Value::String(link)) = object.get_mut(key) {
                *link = HttpUrlLog(link).to_string();
            }
        }

        fmt::Debug::fmt(&Value::Object(object), f)
    }
}

/// The batch response body, in no particular order.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphBatchResponses {
    /// The responses, one per request.
    #[serde(default)]
    pub responses: Vec<MsgraphBatchResponse>,
}

#[derive(Serialize)]
struct Body<'a> {
    requests: &'a [MsgraphBatchRequest],
}

/// Sends a Microsoft Graph batch.
///
/// Sends `requests`, between 1 and [`MSGRAPH_BATCH_MAX_REQUESTS`]
/// with unique ids.
pub async fn msgraph_batch<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    requests: &[MsgraphBatchRequest],
) -> Result<MsgraphSendOutput<MsgraphBatchResponses>, MsgraphSendError> {
    debug!("prepare microsoft graph batch");
    trace!("requests: {requests:?}");

    if requests.is_empty() || requests.len() > MSGRAPH_BATCH_MAX_REQUESTS {
        let err = MsgraphSendError::InvalidRequest(format!(
            "Batch must hold between 1 and {MSGRAPH_BATCH_MAX_REQUESTS} requests"
        ));
        return Err(err);
    }

    for (i, request) in requests.iter().enumerate() {
        if requests[..i].iter().any(|prev| prev.id == request.id) {
            let err = MsgraphSendError::InvalidRequest(format!(
                "Batch request id `{}` is not unique",
                request.id
            ));
            return Err(err);
        }
    }

    let url = Url::parse(MSGRAPH_API_BASE)?.join("$batch")?;
    let request = MsgraphRequest::post_json(http_auth, url, &Body { requests })?;

    let out = msgraph_send(io, request).await?;
    debug!("batch sent");
    trace!("out: {out:?}");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use crate::v1::{rest::batch::MsgraphBatchResponses, send::MsgraphSendError};

    #[test]
    fn batch_response_decodes_base64_bodies_and_retry_after() {
        let body = r#"{
            "responses": [
                { "id": "1", "status": 200, "headers": { "Content-Type": "message/rfc822" }, "body": "U3ViamVjdDogSGkNCg0KSGVsbG8=" },
                { "id": "2", "status": 204, "body": null },
                { "id": "3", "status": 200, "body": "not base64!" },
                { "id": "4", "status": 200, "body": { "id": "AAA" } },
                { "id": "5", "status": 429, "headers": { "Retry-After": "7" }, "body": { "error": { "code": "TooManyRequests", "message": "Throttled" } } },
                { "id": "6", "status": 503, "headers": { "retry-after": "Wed, 21 Oct 2026 07:28:00 GMT" } },
                { "id": "7", "status": 200, "body": "U3ViamVjdDogSGkNCg0K\r\nSGVsbG8" },
                { "id": "8", "status": 200, "body": "U3ViamVjdDogSGkNCg0K*SGVsbG8=" }
            ]
        }"#;

        let responses: MsgraphBatchResponses = serde_json::from_str(body).unwrap();
        let mut responses = responses.responses.into_iter();
        let mut next = || responses.next().unwrap();

        assert_eq!(next().bytes().unwrap(), b"Subject: Hi\r\n\r\nHello");
        assert!(next().bytes().unwrap().is_empty());
        assert!(matches!(
            next().bytes(),
            Err(MsgraphSendError::ParseResponse(_))
        ));
        assert!(matches!(
            next().bytes(),
            Err(MsgraphSendError::ParseResponse(_))
        ));

        let throttled = next();
        assert_eq!(throttled.retry_after(), Some(7));
        let err = throttled.bytes().unwrap_err();
        assert_eq!(err.status(), Some(429));
        assert_eq!(err.retry_after(), Some(Duration::from_secs(7)));
        assert!(err.is_retryable());

        assert_eq!(next().retry_after(), None);

        assert_eq!(next().bytes().unwrap(), b"Subject: Hi\r\n\r\nHello");
        assert!(matches!(
            next().bytes(),
            Err(MsgraphSendError::ParseResponse(_))
        ));
    }
}
