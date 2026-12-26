//! # Contact folder get
//!
//! Get a Microsoft Graph contact folder
//! (`GET /me/contactFolders/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/contactfolder-get>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::contact_folders::MsgraphContactFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Gets a Microsoft Graph contact folder.
///
/// Gets the contact folder `id`.
pub async fn msgraph_contact_folder_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphContactFolder>, MsgraphSendError> {
    debug!("prepare microsoft graph contact folder retrieval");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/contactFolders/{}", path_segment(id)?))?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("contact folder retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
