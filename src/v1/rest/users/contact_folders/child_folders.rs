//! List the child folders of a Microsoft Graph contact folder
//! (`GET /me/contactFolders/{id}/childFolders`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/contactfolder-list-childfolders>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    query::to_query_pairs,
    rest::users::contact_folders::list::{
        MsgraphContactFoldersListParams, MsgraphContactFoldersListResponse,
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
pub async fn msgraph_contact_child_folders_list<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    id: &str,
    params: &MsgraphContactFoldersListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphContactFoldersListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contact child folders listing");
    trace!("id: {id:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!(
        "{user}/contactFolders/{}/childFolders",
        path_segment(id)?
    ))?;
    url.query_pairs_mut().extend_pairs(to_query_pairs(params));

    let request = MsgraphRequest::get(auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("contact child folders listed");
    trace!("out: {out:?}");
    Ok(out)
}
