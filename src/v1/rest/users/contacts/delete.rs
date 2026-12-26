//! # Contact delete
//!
//! Delete a Microsoft Graph contact (`DELETE /me/contacts/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/contact-delete>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::send::{
    MSGRAPH_API_BASE, MsgraphNoResponse, MsgraphRequest, MsgraphSendError, MsgraphSendOutput,
    msgraph_send, path_segment, user_path,
};

/// Deletes a Microsoft Graph contact.
///
/// Deletes the contact `id`.
pub async fn msgraph_contact_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contact deletion");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/contacts/{}", path_segment(id)?))?;
    let request = MsgraphRequest::delete(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("contact deleted");
    trace!("out: {out:?}");
    Ok(out)
}
