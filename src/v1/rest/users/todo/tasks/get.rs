//! # To Do task get
//!
//! Get a Microsoft To Do task (`GET /me/todo/lists/{id}/tasks/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotask-get>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::todo::tasks::MsgraphTodoTask,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Gets a Microsoft To Do task.
///
/// Gets the task `id` of the list `list_id`, trimmed to the
/// `$select`ed properties and `$expand`ing the given navigation
/// clause when either is passed.
///
/// Extended properties and checklist items come back only expanded.
pub async fn msgraph_todo_task_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    list_id: &str,
    id: &str,
    select: Option<&str>,
    expand: Option<&str>,
) -> Result<MsgraphSendOutput<MsgraphTodoTask>, MsgraphSendError> {
    debug!("prepare microsoft graph to do task retrieval");
    trace!("list: {list_id:?}, id: {id:?}");
    trace!("select: {select:?}, expand: {expand:?}");

    let user = user_path(user_id)?;
    let path = format!(
        "{user}/todo/lists/{}/tasks/{}",
        path_segment(list_id)?,
        path_segment(id)?
    );
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;

    if let Some(select) = select {
        url.query_pairs_mut().append_pair("$select", select);
    }
    if let Some(expand) = expand {
        url.query_pairs_mut().append_pair("$expand", expand);
    }

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do task retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
