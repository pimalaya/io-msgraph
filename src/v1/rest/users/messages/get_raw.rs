//! # Message get raw
//!
//! Get the raw MIME content of a Microsoft Graph message
//! (`GET /me/messages/{id}/$value`).
//!
//! Unlike the other coroutines, the `$value` endpoint returns the raw
//! RFC 5322 message rather than JSON, so this goes through
//! [`msgraph_send_bytes`] and gives the body bytes, held whole and
//! bounded by io-http's default, [`HTTP_DEFAULT_MAX_BODY_LEN`].
//!
//! <https://learn.microsoft.com/en-us/graph/outlook-get-mime-message>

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

/// Gets the raw RFC 5322 MIME content of the Microsoft Graph message
/// `id`.
pub async fn msgraph_message_get_raw<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<Vec<u8>>, MsgraphSendError> {
    debug!("prepare microsoft graph message raw retrieval");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/messages/{}/$value", path_segment(id)?))?;

    let request = MsgraphRequest::get_bytes(http_auth, url);
    let out = msgraph_send_bytes(io, request, HTTP_DEFAULT_MAX_BODY_LEN).await?;

    debug!("message raw retrieved");
    trace!("len: {}", out.response.len());

    Ok(out)
}
