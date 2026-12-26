//! # To Do task list
//!
//! List the tasks of a Microsoft To Do list
//! (`GET /me/todo/lists/{id}/tasks`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotasklist-list-tasks>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::{query::http_query_serialize, redact::HttpUrlLog},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    rest::users::todo::tasks::MsgraphTodoTask,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of tasks.
pub type MsgraphTodoTaskListResponse = MsgraphPage<MsgraphTodoTask>;

/// OData query parameters for listing tasks.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphTodoTaskListParams<'a> {
    /// Maximum number of tasks per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of tasks to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// OData filter expression (`$filter`).
    #[serde(rename = "$filter")]
    pub filter: Option<&'a str>,
    /// Comma-separated sort properties (`$orderby`).
    #[serde(rename = "$orderby")]
    pub orderby: Option<&'a str>,
    /// Navigation clause to expand (`$expand`).
    #[serde(rename = "$expand")]
    pub expand: Option<&'a str>,
}

/// Lists the tasks of a Microsoft To Do list.
///
/// Lists the tasks of the list `list_id`.
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_todo_task_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    list_id: &str,
    params: &MsgraphTodoTaskListParams<'_>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphTodoTaskListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do tasks listing");
    trace!("list: {list_id:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let path = format!("{user}/todo/lists/{}/tasks", path_segment(list_id)?);
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("to do tasks listed");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a listing from an `@odata.nextLink`, sent as-is. A link
/// off the Microsoft Graph origin is refused.
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_todo_task_list_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphTodoTaskListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do tasks listing from link");
    trace!("link: {}", HttpUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("to do tasks listed");
    trace!("out: {out:?}");
    Ok(out)
}
