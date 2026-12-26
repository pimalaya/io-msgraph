//! # To Do list delta
//!
//! Track changes to Microsoft To Do task lists
//! (`GET /me/todo/lists/delta`).
//!
//! An initial request enumerates every list and ends with an
//! `@odata.deltaLink`; following that link returns only what changed
//! since, removals arriving as `@removed`-marked rows. An expired link
//! answers HTTP 410; the consumer falls back to an initial request.
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotasklist-delta>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::redact::HttpUrlLog};
use log::{debug, trace};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    rest::users::{contacts::delta::MsgraphRemoved, todo::lists::MsgraphTodoList},
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// One page of a task lists delta round.
///
/// More pages follow through `next_link`; the round ends when
/// `delta_link` arrives (the token of the next round).
pub type MsgraphTodoListDeltaResponse = MsgraphPage<MsgraphTodoListDelta>;

/// One list row of a delta page: the list (only its id when the row is
/// a removal), plus the `@removed` marker.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphTodoListDelta {
    /// The changed list.
    #[serde(flatten)]
    pub list: MsgraphTodoList,
    /// The removal marker, present when the row is a removal.
    #[serde(default, rename = "@removed", skip_serializing_if = "Option::is_none")]
    pub removed: Option<MsgraphRemoved>,
}

/// Starts a delta round over the user's task lists;
/// [`msgraph_todo_list_delta_from_link`] continues it.
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_todo_list_delta<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphTodoListDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do lists delta");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/todo/lists/delta"))?;
    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("to do lists delta page received");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a round from an `@odata.nextLink`, or starts the next
/// round from a saved `@odata.deltaLink`, sent as-is. A link off the
/// Microsoft Graph origin is refused.
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_todo_list_delta_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphTodoListDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do lists delta from link");
    trace!("link: {}", HttpUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("to do lists delta page received");
    trace!("out: {out:?}");
    Ok(out)
}
