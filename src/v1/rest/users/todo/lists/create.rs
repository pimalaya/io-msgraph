//! Create a Microsoft To Do task list (`POST /me/todo/lists`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todo-post-lists>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::todo::lists::MsgraphTodoList,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// Creates a Microsoft To Do task list.
///
/// Creates the task list.
pub async fn msgraph_todo_list_create<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    list: &MsgraphTodoList,
) -> Result<MsgraphSendOutput<MsgraphTodoList>, MsgraphSendError> {
    debug!("prepare microsoft graph to do list creation");
    trace!("list: {list:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/todo/lists"))?;
    let request = MsgraphRequest::post_json(auth, url, list)?;

    let out = msgraph_send(io, request).await?;
    debug!("to do list created");
    trace!("out: {out:?}");
    Ok(out)
}
