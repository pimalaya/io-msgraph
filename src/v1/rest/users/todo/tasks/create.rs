//! Create a Microsoft To Do task (`POST /me/todo/lists/{id}/tasks`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotasklist-post-tasks>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::todo::tasks::MsgraphTodoTask,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Creates a Microsoft To Do task.
///
/// Creates the task in the list `list_id`, its linked resources and
/// extended properties included.
pub async fn msgraph_todo_task_create<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    list_id: &str,
    task: &MsgraphTodoTask,
) -> Result<MsgraphSendOutput<MsgraphTodoTask>, MsgraphSendError> {
    debug!("prepare microsoft graph to do task creation");
    trace!("list: {list_id:?}");
    trace!("task: {task:?}");

    let user = user_path(user_id)?;
    let path = format!("{user}/todo/lists/{}/tasks", path_segment(list_id)?);
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::post_json(auth, url, task)?;

    let out = msgraph_send(io, request).await?;
    debug!("to do task created");
    trace!("out: {out:?}");
    Ok(out)
}
