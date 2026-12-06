//! Update a Microsoft To Do task
//! (`PATCH /me/todo/lists/{id}/tasks/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotask-update>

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

/// Updates a Microsoft To Do task.
///
/// Patches the task `id` of the list `list_id` with the set and null
/// fields of `task`; linked resources and checklist items are not
/// written this way.
pub async fn msgraph_todo_task_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    list_id: &str,
    id: &str,
    task: &MsgraphTodoTask,
) -> Result<MsgraphSendOutput<MsgraphTodoTask>, MsgraphSendError> {
    debug!("prepare microsoft graph to do task update");
    trace!("list: {list_id:?}, id: {id:?}");
    trace!("task: {task:?}");

    let user = user_path(user_id)?;
    let path = format!(
        "{user}/todo/lists/{}/tasks/{}",
        path_segment(list_id)?,
        path_segment(id)?
    );
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::patch_json(http_auth, url, task)?;

    let out = msgraph_send(io, request).await?;
    debug!("to do task updated");
    trace!("out: {out:?}");
    Ok(out)
}
