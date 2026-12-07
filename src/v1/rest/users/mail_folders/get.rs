//! # Mail folder get
//!
//! Get a Microsoft Graph mail folder (`GET /me/mailFolders/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/mailfolder-get>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::mail_folders::MsgraphMailFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Gets a Microsoft Graph mail folder.
///
/// Gets the mail folder `id` (an id or a well-known name such as
/// `inbox`).
pub async fn msgraph_mail_folder_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphMailFolder>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folder retrieval");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/mailFolders/{}", path_segment(id)?))?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("mail folder retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
