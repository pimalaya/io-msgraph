//! # Attachment list
//!
//! List a Microsoft Graph message's attachments
//! (`GET /me/messages/{id}/attachments`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-list-attachments>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::messages::attachments::MsgraphAttachment,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of attachments.
pub type MsgraphAttachmentListResponse = MsgraphPage<MsgraphAttachment>;

/// Lists the attachments of a Microsoft Graph message.
///
/// Lists the attachments of the message `message_id`.
pub async fn msgraph_attachment_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    message_id: &str,
) -> Result<MsgraphSendOutput<MsgraphAttachmentListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph attachments listing");
    trace!("message_id: {message_id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/messages/{}/attachments",
        path_segment(message_id)?
    ))?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("attachments listed");
    trace!("out: {out:?}");
    Ok(out)
}
