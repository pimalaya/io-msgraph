//! # Message create from MIME
//!
//! Create a Microsoft Graph message from raw MIME (`POST /me/messages`
//! or `POST /me/mailFolders/{folder}/messages`); the MIME is
//! base64-encoded and posted as `text/plain`, as Graph requires, and the
//! created draft message resource is returned.
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-post-messages>

use alloc::{format, vec::Vec};

use base64_codec::codec::Base64Codec;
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

/// Creates a Microsoft Graph draft message from raw RFC 5322 MIME.
///
/// Creates the draft in the mailbox root, or in `folder` when given
/// (a folder id or a well-known name such as `drafts`).
pub async fn msgraph_message_create_mime<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    folder: Option<&str>,
    raw: &[u8],
) -> Result<MsgraphSendOutput<MsgraphMessage>, MsgraphSendError> {
    debug!("prepare microsoft graph message creation (mime)");
    trace!("folder: {folder:?}");
    trace!("raw len: {}", raw.len());

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!("{user}/mailFolders/{}/messages", path_segment(folder)?),
        None => format!("{user}/messages"),
    };
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let mut body = Vec::new();
    Base64Codec::default().encode_vec(raw, &mut body);

    let request = MsgraphRequest::post_text(http_auth, url, body);

    let out = msgraph_send(io, request).await?;
    debug!("message created (mime)");
    trace!("out: {out:?}");
    Ok(out)
}
