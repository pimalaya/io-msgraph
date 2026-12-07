//! # To Do list get
//!
//! Get a Microsoft To Do task list (`GET /me/todo/lists/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotasklist-get>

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

/// Gets a Microsoft To Do task list.
///
/// Gets the task list `id`.
pub async fn msgraph_todo_list_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphTodoList>, MsgraphSendError> {
    debug!("prepare microsoft graph to do list retrieval");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/todo/lists/{}", path_segment(id)?))?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("to do list retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
