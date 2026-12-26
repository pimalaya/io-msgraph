//! # Message send
//!
//! Send a Microsoft Graph draft message
//! (`POST /me/messages/{id}/send`); the draft is moved to Sent Items.
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-send>

use alloc::{format, vec::Vec};

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphNoResponse, MsgraphRequest, MsgraphSendError, MsgraphSendOutput,
    msgraph_send, path_segment, user_path,
};

/// Sends an existing Microsoft Graph draft message.
///
/// Sends the draft message `id`.
pub async fn msgraph_message_send<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph draft send");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/messages/{}/send", path_segment(id)?))?;
    let request = MsgraphRequest::with_method(http_auth, "POST", url, None, Vec::new());

    let out = msgraph_send(io, request).await?;
    debug!("draft sent");
    trace!("out: {out:?}");
    Ok(out)
}
