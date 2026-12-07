//! # Attachment get raw
//!
//! Get the raw content of a Microsoft Graph attachment
//! (`GET /me/messages/{id}/attachments/{aid}/$value`).
//!
//! Like the message `$value` endpoint, this returns the decoded
//! attachment bytes rather than JSON, so it goes through
//! [`msgraph_send_bytes`] and gives the body bytes, held whole and
//! bounded by io-http's default, [`HTTP_DEFAULT_MAX_BODY_LEN`].
//!
//! <https://learn.microsoft.com/en-us/graph/api/attachment-get>

use alloc::{format, vec::Vec};

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc9110::send::HTTP_DEFAULT_MAX_BODY_LEN};
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send_bytes,
    path_segment, user_path,
};

/// Gets the raw content of the attachment `attachment_id` of the
/// Microsoft Graph message `message_id`.
pub async fn msgraph_attachment_get_raw<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<MsgraphSendOutput<Vec<u8>>, MsgraphSendError> {
    debug!("prepare microsoft graph attachment raw retrieval");
    trace!("message_id: {message_id:?}");
    trace!("attachment_id: {attachment_id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/messages/{}/attachments/{}/$value",
        path_segment(message_id)?,
        path_segment(attachment_id)?
    ))?;

    let request = MsgraphRequest::get_bytes(http_auth, url);
    let out = msgraph_send_bytes(io, request, HTTP_DEFAULT_MAX_BODY_LEN).await?;

    debug!("attachment raw retrieved");
    trace!("len: {}", out.response.len());

    Ok(out)
}
