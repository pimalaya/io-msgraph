//! Track changes to Microsoft Graph messages
//! (`GET /me/messages/delta` or
//! `GET /me/mailFolders/{id}/messages/delta`).
//!
//! An initial request (no delta link) enumerates every message and
//! ends with an `@odata.deltaLink`; feeding that link back through
//! [`msgraph_messages_delta_from_link`] returns only what changed
//! since. Changed rows carry the full message, or only the properties
//! named by `$select`. The delta endpoint takes no `$search`, and a
//! `$filter` only on the reception date (`receivedDateTime ge
//! {instant}` or `gt`); see [`MsgraphMessagesDeltaParams`]. Pages
//! hold 10 messages unless the request prefers more
//! (`max_page_size`). Removals arrive as
//! `@removed`-marked rows carrying a reason. A round is over when
//! `@odata.deltaLink` replaces `@odata.nextLink` in the page. An
//! expired link answers HTTP 410; the consumer falls back to an
//! initial request.
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-delta>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    query::to_query_pairs,
    rest::users::{contacts::delta::MsgraphRemoved, messages::MsgraphMessage},
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, MsgraphUrlLog,
        msgraph_send, path_segment, user_path,
    },
};

/// One page of a messages delta round.
///
/// More pages follow through `next_link`; the round ends when
/// `delta_link` arrives (the token of the next round).
pub type MsgraphMessagesDeltaResponse = MsgraphPage<MsgraphMessageDelta>;

/// One message row of a delta page: the message (only its id when the
/// row is a removal), plus the `@removed` marker.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphMessageDelta {
    /// The changed message.
    #[serde(flatten)]
    pub message: MsgraphMessage,
    /// The removal marker, present when the row is a removal.
    #[serde(default, rename = "@removed", skip_serializing_if = "Option::is_none")]
    pub removed: Option<MsgraphRemoved>,
}

/// OData options of a messages delta round, sent on its first request
/// (the links Graph hands back carry them on).
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphMessagesDeltaParams<'a> {
    /// Comma-separated properties to return (`$select`); the id always
    /// rides along.
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// OData filter expression (`$filter`). The delta endpoint only
    /// takes one on the reception date, such as
    /// `receivedDateTime ge 2026-01-01T00:00:00Z`.
    #[serde(rename = "$filter")]
    pub filter: Option<&'a str>,
    /// Navigation properties to expand (`$expand`), such as
    /// `singleValueExtendedProperties($filter=id eq 'Integer 0x0E08')`.
    #[serde(rename = "$expand")]
    pub expand: Option<&'a str>,
    /// At most this many messages per page
    /// (`Prefer: odata.maxpagesize`), a header rather than a query
    /// option.
    #[serde(skip)]
    pub max_page_size: Option<u32>,
}

/// Starts a messages delta round over the whole mailbox, or over
/// `folder` when given (a folder id or a well-known name such as
/// `inbox`).
///
/// `select` trims each row to the named properties (the id always rides
/// along). `max_page_size` asks Graph for at most that many items per
/// page (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]), on this first request only: ask it
/// again on every [`msgraph_messages_delta_from_link`] of the round. The
/// other OData options go through [`msgraph_messages_delta_with_params`].
pub async fn msgraph_messages_delta<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    folder: Option<&str>,
    select: Option<&str>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphMessagesDeltaResponse>, MsgraphSendError> {
    let params = MsgraphMessagesDeltaParams {
        select,
        max_page_size,
        ..Default::default()
    };

    msgraph_messages_delta_with_params(io, auth, user_id, folder, &params).await
}

/// Starts a messages delta round like [`msgraph_messages_delta`], with
/// the OData options of `params`. Its page size, when set, goes on this
/// first request only: ask it again on every
/// [`msgraph_messages_delta_from_link`] of the round.
pub async fn msgraph_messages_delta_with_params<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    folder: Option<&str>,
    params: &MsgraphMessagesDeltaParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphMessagesDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph messages delta");
    trace!("folder: {folder:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!(
            "{user}/mailFolders/{}/messages/delta",
            path_segment(folder)?
        ),
        None => format!("{user}/messages/delta"),
    };
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    url.query_pairs_mut().extend_pairs(to_query_pairs(params));

    let request = MsgraphRequest::get(auth, url).max_page_size_opt(params.max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("messages delta page received");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a messages delta round from an `@odata.nextLink`, or starts
/// the next round from a saved `@odata.deltaLink`.
///
/// The link already carries the server-issued token, so it is sent as-is
/// through a plain GET. A link off the Microsoft Graph origin is refused.
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]): Graph keeps no memory of it across
/// pages.
pub async fn msgraph_messages_delta_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphMessagesDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph messages delta from link");
    trace!("link: {}", MsgraphUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("messages delta page received");
    trace!("out: {out:?}");
    Ok(out)
}
