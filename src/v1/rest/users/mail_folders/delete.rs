//! # Mail folder delete
//!
//! Delete a Microsoft Graph mail folder (`DELETE /me/mailFolders/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/mailfolder-delete>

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

/// Deletes a Microsoft Graph mail folder.
///
/// Deletes the mail folder `id`.
pub async fn msgraph_mail_folder_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folder deletion");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/mailFolders/{}", path_segment(id)?))?;
    let request = MsgraphRequest::delete(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("mail folder deleted");
    trace!("out: {out:?}");
    Ok(out)
}
