//! Update a Microsoft Graph mail folder (`PATCH /me/mailFolders/{id}`);
//! used to rename a folder via its `displayName`.
//!
//! <https://learn.microsoft.com/en-us/graph/api/mailfolder-update>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::mail_folders::MsgraphMailFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Updates a Microsoft Graph mail folder.
///
/// Patches the mail folder `id` with the set fields of `folder`.
pub async fn msgraph_mail_folder_update<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    id: &str,
    folder: &MsgraphMailFolder,
) -> Result<MsgraphSendOutput<MsgraphMailFolder>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folder update");
    trace!("id: {id:?}");
    trace!("folder: {folder:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/mailFolders/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(auth, url, folder)?;

    let out = msgraph_send(io, request).await?;
    debug!("mail folder updated");
    trace!("out: {out:?}");
    Ok(out)
}
