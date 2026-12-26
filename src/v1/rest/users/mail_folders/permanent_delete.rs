//! # Mail folder permanent delete
//!
//! Permanently delete a Microsoft Graph mail folder
//! (`POST /me/mailFolders/{id}/permanentDelete`).
//!
//! A plain delete moves the mail folder to Deleted Items, where it stays until
//! that folder is emptied; this one removes it to the Recoverable Items
//! folder at once.
//!
//! <https://learn.microsoft.com/en-us/graph/api/mailfolder-permanentdelete>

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

/// Permanently deletes a Microsoft Graph mail folder.
///
/// Permanently deletes the mail folder `id`.
pub async fn msgraph_mail_folder_permanent_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folder permanent deletion");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/mailFolders/{}/permanentDelete",
        path_segment(id)?
    ))?;
    let body = b"{}".to_vec();
    let request =
        MsgraphRequest::with_method(http_auth, "POST", url, Some("application/json"), body);

    let out = msgraph_send(io, request).await?;
    debug!("mail folder permanently deleted");
    trace!("out: {out:?}");
    Ok(out)
}
