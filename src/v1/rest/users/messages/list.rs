//! List Microsoft Graph messages (`GET /me/messages` or
//! `GET /me/mailFolders/{id}/messages`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-messages>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::messages::MsgraphMessage,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of messages, with their count when `$count` asked for it.
pub type MsgraphMessageListResponse = MsgraphPage<MsgraphMessage>;

/// OData query parameters for listing messages.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphMessageListParams<'a> {
    /// Maximum number of messages per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of messages to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// OData filter expression (`$filter`).
    #[serde(rename = "$filter")]
    pub filter: Option<&'a str>,
    /// Navigation properties to expand (`$expand`), such as
    /// `singleValueExtendedProperties($filter=id eq 'Integer 0x0E08')`.
    #[serde(rename = "$expand")]
    pub expand: Option<&'a str>,
    /// Comma-separated sort properties (`$orderby`).
    #[serde(rename = "$orderby")]
    pub orderby: Option<&'a str>,
    /// Whether the total count rides along the page (`$count`).
    #[serde(rename = "$count")]
    pub count: Option<bool>,
    /// OData `$search` over the message collection (e.g. `"subject:foo"`
    /// or a bare term); Graph wraps a bare term as a free-text search.
    #[serde(rename = "$search")]
    pub search: Option<&'a str>,
}

/// Lists the Microsoft Graph messages of a mailbox or mail folder.
///
/// Lists messages in the whole mailbox, or in `folder` when given (a
/// folder id or a well-known name such as `inbox`).
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_message_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    folder: Option<&str>,
    params: &MsgraphMessageListParams<'_>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphMessageListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph messages listing");
    trace!("folder: {folder:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!("{user}/mailFolders/{}/messages", path_segment(folder)?),
        None => format!("{user}/messages"),
    };
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("messages listed");
    trace!("out: {out:?}");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::v1::rest::users::messages::list::MsgraphMessageListResponse;

    #[test]
    fn a_counted_page_carries_its_count() {
        let body = r#"{"@odata.count":3,"value":[]}"#;
        let page: MsgraphMessageListResponse = serde_json::from_str(body).unwrap();
        assert_eq!(page.count, Some(3));
    }
}
