//! List Microsoft To Do task lists (`GET /me/todo/lists`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todo-list-lists>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    query::to_query_pairs,
    rest::users::todo::lists::MsgraphTodoList,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, MsgraphUrlLog,
        msgraph_send, user_path,
    },
};

/// One page of task lists.
pub type MsgraphTodoListsListResponse = MsgraphPage<MsgraphTodoList>;

/// OData query parameters for listing task lists.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphTodoListsListParams<'a> {
    /// Maximum number of lists per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of lists to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// OData filter expression (`$filter`).
    #[serde(rename = "$filter")]
    pub filter: Option<&'a str>,
}

/// Lists the Microsoft To Do task lists of the user.
pub async fn msgraph_todo_lists_list<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    params: &MsgraphTodoListsListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphTodoListsListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do lists listing");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/todo/lists"))?;
    url.query_pairs_mut().extend_pairs(to_query_pairs(params));

    let request = MsgraphRequest::get(auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do lists listed");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a task lists listing from an `@odata.nextLink`, sent as-is.
/// A link off the Microsoft Graph origin is refused.
pub async fn msgraph_todo_lists_list_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    link: &str,
) -> Result<MsgraphSendOutput<MsgraphTodoListsListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do lists listing from link");
    trace!("link: {}", MsgraphUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do lists listed");
    trace!("out: {out:?}");
    Ok(out)
}
