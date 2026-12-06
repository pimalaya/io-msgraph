//! Add a file attachment to a Microsoft Graph message
//! (`POST /me/messages/{id}/attachments`); returns the created
//! attachment.
//!
//! Only the `fileAttachment` subtype is created here: the raw content is
//! base64-encoded into `contentBytes`, as Graph requires.
//!
//! One request takes a file under 3 MB
//! ([`MSGRAPH_ATTACHMENT_MAX_LEN`]). Graph takes a larger one through an
//! upload session, which this crate does not model yet.
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-post-attachments>

use alloc::{format, string::String, vec::Vec};

use base64_codec::codec::Base64Codec;
use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use serde::Serialize;
use url::Url;

use crate::v1::{
    rest::users::messages::attachments::MsgraphAttachment,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Longest content, in octets, one attachment create request takes.
///
/// <https://learn.microsoft.com/en-us/graph/outlook-large-attachments>
pub const MSGRAPH_ATTACHMENT_MAX_LEN: usize = 3 * 1024 * 1024;

/// Body of the file attachment create request.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MsgraphAttachmentCreateRequest<'a> {
    #[serde(rename = "@odata.type")]
    odata_type: &'a str,
    name: &'a str,
    /// The content in base64. The base64 alphabet is ASCII, so turning the
    /// encoded bytes into a string never falls back to the empty default.
    content_bytes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_type: Option<&'a str>,
}

/// Adds a file attachment to a Microsoft Graph message.
///
/// Adds a `fileAttachment` named `name` carrying `content`, with
/// an optional MIME `content_type`.
///
/// The raw content bytes are base64-encoded into `contentBytes`,
/// as Graph requires. A content over
/// [`MSGRAPH_ATTACHMENT_MAX_LEN`] is refused with
/// [`MsgraphSendError::InvalidRequest`].
pub async fn msgraph_attachment_create<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    message_id: &str,
    name: &str,
    content: &[u8],
    content_type: Option<&str>,
) -> Result<MsgraphSendOutput<MsgraphAttachment>, MsgraphSendError> {
    debug!("prepare microsoft graph attachment for creation");
    trace!("message_id: {message_id:?}");
    trace!("name: {name:?}");
    trace!("content_type: {content_type:?}");

    if content.len() > MSGRAPH_ATTACHMENT_MAX_LEN {
        let len = content.len();
        let reason = format!(
            "an attachment of {len} octets is over the {MSGRAPH_ATTACHMENT_MAX_LEN} one request takes"
        );
        return Err(MsgraphSendError::InvalidRequest(reason));
    }

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/messages/{}/attachments",
        path_segment(message_id)?
    ))?;

    let mut content_bytes = Vec::new();
    Base64Codec::default().encode_vec(content, &mut content_bytes);
    let content_bytes = String::from_utf8(content_bytes).unwrap_or_default();

    let body = MsgraphAttachmentCreateRequest {
        odata_type: "#microsoft.graph.fileAttachment",
        name,
        content_bytes,
        content_type,
    };
    let request = MsgraphRequest::post_json(auth, url, &body)?;

    let out = msgraph_send(io, request).await?;
    debug!("attachment created");
    trace!("out: {out:?}");
    Ok(out)
}
