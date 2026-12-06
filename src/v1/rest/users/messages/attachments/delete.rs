//! Delete a Microsoft Graph attachment
//! (`DELETE /me/messages/{id}/attachments/{aid}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/attachment-delete>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphNoResponse, MsgraphRequest, MsgraphSendError, MsgraphSendOutput,
    msgraph_send, path_segment, user_path,
};

/// Deletes an attachment of a Microsoft Graph message.
///
/// Deletes the attachment `attachment_id` of the message
/// `message_id`.
pub async fn msgraph_attachment_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph attachment deletion");
    trace!("message_id: {message_id:?}");
    trace!("attachment_id: {attachment_id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/messages/{}/attachments/{}",
        path_segment(message_id)?,
        path_segment(attachment_id)?
    ))?;
    let request = MsgraphRequest::delete(auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("attachment deleted");
    trace!("out: {out:?}");
    Ok(out)
}
