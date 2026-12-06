//! Create a Microsoft Graph contact (`POST /me/contacts` or
//! `POST /me/contactFolders/{id}/contacts`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-post-contacts>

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

/// Creates a Microsoft Graph contact.
///
/// Creates the contact in the default Contacts folder, or in
/// `folder` when given (a contact folder id).
pub async fn msgraph_contact_create<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    folder: Option<&str>,
    contact: &MsgraphContact,
) -> Result<MsgraphSendOutput<MsgraphContact>, MsgraphSendError> {
    debug!("prepare microsoft graph contact for creation");
    trace!("folder: {folder:?}");
    trace!("contact: {contact:?}");

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!("{user}/contactFolders/{}/contacts", path_segment(folder)?),
        None => format!("{user}/contacts"),
    };
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::post_json(auth, url, contact)?;

    let out = msgraph_send(io, request).await?;
    debug!("contact created");
    trace!("out: {out:?}");
    Ok(out)
}
