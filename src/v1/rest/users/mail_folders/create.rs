//! Create a Microsoft Graph mail folder (`POST /me/mailFolders`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-post-mailfolders>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::mail_folders::MsgraphMailFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// Creates a Microsoft Graph mail folder.
///
/// Creates `folder`, whose `display_name` must not be empty.
pub async fn msgraph_mail_folder_create<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    folder: &MsgraphMailFolder,
) -> Result<MsgraphSendOutput<MsgraphMailFolder>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folder for creation");
    trace!("folder: {folder:?}");

    if folder.display_name.trim().is_empty() {
        let err = MsgraphSendError::InvalidRequest("Mail folder name cannot be empty".into());
        return Err(err);
    }

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/mailFolders"))?;
    let request = MsgraphRequest::post_json(auth, url, folder)?;

    let out = msgraph_send(io, request).await?;
    debug!("mail folder created");
    trace!("out: {out:?}");
    Ok(out)
}
