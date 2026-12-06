//! Update a Microsoft To Do task list (`PATCH /me/todo/lists/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotasklist-update>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::todo::lists::MsgraphTodoList,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Updates a Microsoft To Do task list.
///
/// Patches the task list `id` with the set and null fields of `list`.
pub async fn msgraph_todo_list_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    list: &MsgraphTodoList,
) -> Result<MsgraphSendOutput<MsgraphTodoList>, MsgraphSendError> {
    debug!("prepare microsoft graph to do list update");
    trace!("id: {id:?}");
    trace!("list: {list:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/todo/lists/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(http_auth, url, list)?;

    let out = msgraph_send(io, request).await?;
    debug!("to do list updated");
    trace!("out: {out:?}");
    Ok(out)
}
