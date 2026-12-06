//! Update a Microsoft Graph contact folder
//! (`PATCH /me/contactFolders/{id}`); used to rename a folder via its
//! `displayName`.
//!
//! <https://learn.microsoft.com/en-us/graph/api/contactfolder-update>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::contact_folders::MsgraphContactFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Updates a Microsoft Graph contact folder.
///
/// Patches the contact folder `id` with the set fields of
/// `folder`.
pub async fn msgraph_contact_folder_update<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    id: &str,
    folder: &MsgraphContactFolder,
) -> Result<MsgraphSendOutput<MsgraphContactFolder>, MsgraphSendError> {
    debug!("prepare microsoft graph contact folder update");
    trace!("id: {id:?}");
    trace!("folder: {folder:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/contactFolders/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(auth, url, folder)?;

    let out = msgraph_send(io, request).await?;
    debug!("contact folder updated");
    trace!("out: {out:?}");
    Ok(out)
}
