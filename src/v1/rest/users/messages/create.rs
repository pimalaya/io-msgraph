//! Create a Microsoft Graph draft message (`POST /me/messages` or
//! `POST /me/mailFolders/{id}/messages`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-post-messages>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::messages::MsgraphMessage,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Creates a Microsoft Graph draft message from JSON.
///
/// Creates the draft in the Drafts folder, or in `folder` when given
/// (a folder id or a well-known name such as `drafts`).
pub async fn msgraph_message_create<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    folder: Option<&str>,
    message: &MsgraphMessage,
) -> Result<MsgraphSendOutput<MsgraphMessage>, MsgraphSendError> {
    debug!("prepare microsoft graph message for creation");
    trace!("folder: {folder:?}");
    trace!("message: {message:?}");

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!("{user}/mailFolders/{}/messages", path_segment(folder)?),
        None => format!("{user}/messages"),
    };
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::post_json(http_auth, url, message)?;

    let out = msgraph_send(io, request).await?;
    debug!("message created");
    trace!("out: {out:?}");
    Ok(out)
}
