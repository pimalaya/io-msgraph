//! # Contact folder child folders
//!
//! List the child folders of a Microsoft Graph contact folder
//! (`GET /me/contactFolders/{id}/childFolders`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/contactfolder-list-childfolders>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::contact_folders::list::{
        MsgraphContactFolderListParams, MsgraphContactFolderListResponse,
    },
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Lists the child folders of a Microsoft Graph contact folder.
///
/// Lists the child folders of the contact folder `id`, filtered by
/// the OData `params`.
pub async fn msgraph_contact_child_folder_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    params: &MsgraphContactFolderListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphContactFolderListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contact child folders listing");
    trace!("id: {id:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/contactFolders/{}/childFolders",
        path_segment(id)?
    ))?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("contact child folders listed");
    trace!("out: {out:?}");
    Ok(out)
}
