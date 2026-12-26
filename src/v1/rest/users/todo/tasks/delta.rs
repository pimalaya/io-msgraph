//! # To Do task delta
//!
//! Track changes to the tasks of a Microsoft To Do list
//! (`GET /me/todo/lists/{id}/tasks/delta`).
//!
//! An initial request enumerates every task of the list and ends with an
//! `@odata.deltaLink`; following that link returns only what changed
//! since, removals arriving as `@removed`-marked rows. An expired link
//! answers HTTP 410; the consumer falls back to an initial request.
//!
//! A delta refuses to `$expand` extended properties: a consumer needing
//! them re-reads each changed task by id.
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotask-delta>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::redact::HttpUrlLog};
use log::{debug, trace};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    rest::users::{contacts::delta::MsgraphRemoved, todo::tasks::MsgraphTodoTask},
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of a tasks delta round.
///
/// More pages follow through `next_link`; the round ends when
/// `delta_link` arrives (the token of the next round).
pub type MsgraphTodoTaskDeltaResponse = MsgraphPage<MsgraphTodoTaskDelta>;

/// One task row of a delta page: the task (only its id when the row is
/// a removal), plus the `@removed` marker.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphTodoTaskDelta {
    /// The changed task.
    #[serde(flatten)]
    pub task: MsgraphTodoTask,
    /// The removal marker, present when the row is a removal.
    #[serde(default, rename = "@removed", skip_serializing_if = "Option::is_none")]
    pub removed: Option<MsgraphRemoved>,
}

/// Starts a delta round over the tasks of the list `list_id`;
/// [`msgraph_todo_task_delta_from_link`] continues it.
///
/// `select` trims each row to the named properties (the id always
/// rides along).
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_todo_task_delta<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    list_id: &str,
    select: Option<&str>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphTodoTaskDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do tasks delta");
    trace!("list: {list_id:?}, select: {select:?}");

    let user = user_path(user_id)?;
    let path = format!("{user}/todo/lists/{}/tasks/delta", path_segment(list_id)?);
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    if let Some(select) = select {
        url.query_pairs_mut().append_pair("$select", select);
    }

    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("to do tasks delta page received");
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
pub async fn msgraph_todo_task_delta_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphTodoTaskDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do tasks delta from link");
    trace!("link: {}", HttpUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("to do tasks delta page received");
    trace!("out: {out:?}");
    Ok(out)
}
