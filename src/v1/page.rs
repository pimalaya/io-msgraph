//! Paged collections: the page every listing and every delta round
//! answers ([`MsgraphPage`]) and the coroutine following the links it
//! carries ([`msgraph_page_get`]).
//!
//! <https://learn.microsoft.com/en-us/graph/paging>

use core::fmt;

use alloc::{format, string::String, vec::Vec};

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use io_http::rfc3986::redact::HttpUrlLog;
use log::{debug, trace};
use secrecy::SecretString;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
};

/// One page of a collection: its items and the OData links to what
/// follows.
///
/// Its [`Debug`](fmt::Debug) shows the links without their query, which
/// carries the paging or delta token Graph issued.
#[derive(Clone, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphPage<T> {
    /// The items of the page.
    #[serde(default = "Vec::new")]
    pub value: Vec<T>,
    /// The URL of the next page, when one exists.
    #[serde(default, rename = "@odata.nextLink")]
    pub next_link: Option<String>,
    /// The URL closing a delta round, carrying the token of the next one.
    #[serde(
        default,
        rename = "@odata.deltaLink",
        skip_serializing_if = "Option::is_none"
    )]
    pub delta_link: Option<String>,
    /// The number of items matching the query, when `$count` asked for
    /// it.
    #[serde(
        default,
        rename = "@odata.count",
        skip_serializing_if = "Option::is_none"
    )]
    pub count: Option<u64>,
}

impl<T: fmt::Debug> fmt::Debug for MsgraphPage<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsgraphPage")
            .field("value", &self.value)
            .field("next_link", &self.next_link.as_deref().map(HttpUrlLog))
            .field("delta_link", &self.delta_link.as_deref().map(HttpUrlLog))
            .field("count", &self.count)
            .finish()
    }
}

impl<T> Default for MsgraphPage<T> {
    fn default() -> Self {
        Self {
            value: Vec::new(),
            next_link: None,
            delta_link: None,
            count: None,
        }
    }
}

/// Gets the page of `T` an `@odata.nextLink` or an `@odata.deltaLink`
/// names, sent as it is: it already carries the query and the token
/// Graph issued.
///
/// `max_page_size` asks Graph for at most that many items
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). A link off the origin of
/// [`MSGRAPH_API_BASE`] is refused with
/// [`MsgraphSendError::InvalidRequest`], nothing asked.
pub async fn msgraph_page_get<V, T>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphPage<T>>, MsgraphSendError>
where
    V: Yields<HttpSend>,
    T: DeserializeOwned,
{
    debug!("get microsoft graph page");
    trace!("link: {}", HttpUrlLog(link));

    let request = MsgraphRequest::get(http_auth, link_url(link)?).max_page_size_opt(max_page_size);
    let out: MsgraphSendOutput<MsgraphPage<T>> = msgraph_send(io, request).await?;

    debug!("page received");
    trace!("items: {}", out.response.value.len());

    Ok(out)
}

/// Parses a link Graph issued, refused unless it stays on the origin of
/// [`MSGRAPH_API_BASE`]: the request it builds carries the bearer token.
pub(crate) fn link_url(link: &str) -> Result<Url, MsgraphSendError> {
    let url = Url::parse(link)?;
    let origin = url.origin();

    if origin != Url::parse(MSGRAPH_API_BASE)?.origin() {
        let origin = origin.ascii_serialization();
        let reason = format!("a link to `{origin}` leaves the Microsoft Graph origin");
        return Err(MsgraphSendError::InvalidRequest(reason));
    }

    Ok(url)
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use crate::v1::page::MsgraphPage;

    #[test]
    fn a_page_leaves_out_the_links_and_the_count_it_does_not_hold() {
        let page = MsgraphPage::<String> {
            value: [String::from("a")].into(),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_string(&page).unwrap(),
            r#"{"value":["a"],"@odata.nextLink":null}"#
        );

        let read: MsgraphPage<String> =
            serde_json::from_str(r#"{ "@odata.deltaLink": "d", "@odata.count": 3 }"#).unwrap();
        assert!(read.value.is_empty());
        assert_eq!(read.delta_link.as_deref(), Some("d"));
        assert_eq!(read.count, Some(3));
    }
}
