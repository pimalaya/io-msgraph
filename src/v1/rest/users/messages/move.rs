//! # Message move
//!
//! Move a Microsoft Graph message to a folder
//! (`POST /me/messages/{id}/move`); creates a copy in the destination
//! and returns it with a new id.
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-move>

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
struct MsgraphMessageMoveRequest<'a> {
    destination_id: &'a str,
}

/// Moves a Microsoft Graph message into another folder.
///
/// Moves `id` into `destination` (a folder id or a well-known name
/// such as `archive`).
pub async fn msgraph_message_move<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    destination: &str,
) -> Result<MsgraphSendOutput<MsgraphMessage>, MsgraphSendError> {
    debug!("prepare microsoft graph message move");
    trace!("id: {id:?}");
    trace!("destination: {destination:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/messages/{}/move", path_segment(id)?))?;
    let body = MsgraphMessageMoveRequest {
        destination_id: destination,
    };
    let request = MsgraphRequest::post_json(http_auth, url, &body)?;

    let out = msgraph_send(io, request).await?;
    debug!("message moved");
    trace!("out: {out:?}");
    Ok(out)
}
