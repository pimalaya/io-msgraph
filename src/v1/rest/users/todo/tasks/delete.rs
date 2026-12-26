//! # To Do task delete
//!
//! Delete a Microsoft To Do task
//! (`DELETE /me/todo/lists/{id}/tasks/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotask-delete>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphNoResponse, MsgraphRequest, MsgraphSendError, MsgraphSendOutput,
    msgraph_send, path_segment, user_path,
};

/// Deletes a Microsoft To Do task.
///
/// Deletes the task `id` of the list `list_id`.
pub async fn msgraph_todo_task_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    list_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph to do task deletion");
    trace!("list: {list_id:?}, id: {id:?}");

    let user = user_path(user_id)?;
    let path = format!(
        "{user}/todo/lists/{}/tasks/{}",
        path_segment(list_id)?,
        path_segment(id)?
    );
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::delete(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do task deleted");
    trace!("out: {out:?}");
    Ok(out)
}
