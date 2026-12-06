//! Update a Microsoft Graph contact (`PATCH /me/contacts/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/contact-update>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::contacts::MsgraphContact,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Updates a Microsoft Graph contact.
///
/// Patches the contact `id` with the set and null fields of
/// `contact`.
pub async fn msgraph_contact_update<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    id: &str,
    contact: &MsgraphContact,
) -> Result<MsgraphSendOutput<MsgraphContact>, MsgraphSendError> {
    debug!("prepare microsoft graph contact update");
    trace!("id: {id:?}");
    trace!("contact: {contact:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/contacts/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(auth, url, contact)?;

    let out = msgraph_send(io, request).await?;
    debug!("contact updated");
    trace!("out: {out:?}");
    Ok(out)
}
