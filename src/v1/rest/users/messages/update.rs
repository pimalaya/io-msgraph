//! Update a Microsoft Graph message (`PATCH /me/messages/{id}`); used to
//! change `isRead`, the follow-up flag, categories, etc.
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-update>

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

/// Updates a Microsoft Graph message.
///
/// Patches the message `id` with the set fields of `message`.
pub async fn msgraph_message_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    message: &MsgraphMessage,
) -> Result<MsgraphSendOutput<MsgraphMessage>, MsgraphSendError> {
    debug!("prepare microsoft graph message update");
    trace!("id: {id:?}");
    trace!("message: {message:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/messages/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(http_auth, url, message)?;

    let out = msgraph_send(io, request).await?;
    debug!("message updated");
    trace!("out: {out:?}");
    Ok(out)
}
