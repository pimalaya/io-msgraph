//! # Checklist item list
//!
//! List the checklist items of a Microsoft To Do task
//! (`GET /me/todo/lists/{id}/tasks/{id}/checklistItems`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/todotask-list-checklistitems>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::todo::tasks::checklist_items::MsgraphChecklistItem,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of checklist items.
pub type MsgraphChecklistItemListResponse = MsgraphPage<MsgraphChecklistItem>;

/// Lists the checklist items of a Microsoft To Do task.
///
/// Lists the checklist items of the task `task_id` of the list
/// `list_id`.
pub async fn msgraph_checklist_item_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    list_id: &str,
    task_id: &str,
) -> Result<MsgraphSendOutput<MsgraphChecklistItemListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph checklist items listing");
    trace!("list: {list_id:?}, task: {task_id:?}");

    let user = user_path(user_id)?;
    let path = format!(
        "{user}/todo/lists/{}/tasks/{}/checklistItems",
        path_segment(list_id)?,
        path_segment(task_id)?
    );
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("checklist items listed");
    trace!("out: {out:?}");
    Ok(out)
}
