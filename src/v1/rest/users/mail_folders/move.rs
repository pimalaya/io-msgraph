//! # Mail folder move
//!
//! Move a Microsoft Graph mail folder to another folder
//! (`POST /me/mailFolders/{id}/move`); returns the moved folder.
//!
//! <https://learn.microsoft.com/en-us/graph/api/mailfolder-move>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    rest::users::mail_folders::MsgraphMailFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Body of the mail folder move request (the destination folder id).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MsgraphMailFolderMoveRequest<'a> {
    destination_id: &'a str,
}

/// Moves a Microsoft Graph mail folder into another folder.
///
/// Moves `id` into `destination` (a folder id or a well-known name
/// such as `archive`).
pub async fn msgraph_mail_folder_move<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    destination: &str,
) -> Result<MsgraphSendOutput<MsgraphMailFolder>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folder move");
    trace!("id: {id:?}");
    trace!("destination: {destination:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/mailFolders/{}/move", path_segment(id)?))?;
    let body = MsgraphMailFolderMoveRequest {
        destination_id: destination,
    };
    let request = MsgraphRequest::post_json(http_auth, url, &body)?;

    let out = msgraph_send(io, request).await?;
    debug!("mail folder moved");
    trace!("out: {out:?}");
    Ok(out)
}
