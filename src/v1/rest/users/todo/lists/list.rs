//! # To Do list list
//!
//! List Microsoft To Do task lists (`GET /me/todo/lists`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todo-list-lists>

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
    rest::users::todo::lists::MsgraphTodoList,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// One page of task lists.
pub type MsgraphTodoListListResponse = MsgraphPage<MsgraphTodoList>;

/// OData query parameters for listing task lists.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphTodoListListParams<'a> {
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
pub async fn msgraph_todo_list_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    params: &MsgraphTodoListListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphTodoListListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do lists listing");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/todo/lists"))?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do lists listed");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a task lists listing from an `@odata.nextLink`, sent as-is.
/// A link off the Microsoft Graph origin is refused.
pub async fn msgraph_todo_list_list_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
) -> Result<MsgraphSendOutput<MsgraphTodoListListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do lists listing from link");
    trace!("link: {}", HttpUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do lists listed");
    trace!("out: {out:?}");
    Ok(out)
}
