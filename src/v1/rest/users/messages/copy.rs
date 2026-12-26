//! # Message copy
//!
//! Copy a Microsoft Graph message to a folder
//! (`POST /me/messages/{id}/copy`); returns the new copy.
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-copy>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    rest::users::messages::MsgraphMessage,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MsgraphMessageCopyRequest<'a> {
    destination_id: &'a str,
}

/// Copies a Microsoft Graph message into another folder.
///
/// Copies `id` into `destination` (a folder id or a well-known name
/// such as `archive`).
pub async fn msgraph_message_copy<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    destination: &str,
) -> Result<MsgraphSendOutput<MsgraphMessage>, MsgraphSendError> {
    debug!("prepare microsoft graph message copy");
    trace!("id: {id:?}");
    trace!("destination: {destination:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/messages/{}/copy", path_segment(id)?))?;
    let body = MsgraphMessageCopyRequest {
        destination_id: destination,
    };
    let request = MsgraphRequest::post_json(http_auth, url, &body)?;

    let out = msgraph_send(io, request).await?;
    debug!("message copied");
    trace!("out: {out:?}");
    Ok(out)
}
