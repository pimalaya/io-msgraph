//! # Contact folder list
//!
//! List the Microsoft Graph contact folders
//! (`GET /me/contactFolders`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-contactfolders>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::contact_folders::MsgraphContactFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// One page of contact folders.
pub type MsgraphContactFolderListResponse = MsgraphPage<MsgraphContactFolder>;

/// OData query parameters for listing contact folders.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphContactFolderListParams<'a> {
    /// Maximum number of folders per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of folders to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
}

/// Lists the Microsoft Graph contact folders of a mailbox.
///
/// Lists the top-level contact folders, filtered by the OData
/// `params`.
pub async fn msgraph_contact_folder_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    params: &MsgraphContactFolderListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphContactFolderListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contact folders listing");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/contactFolders"))?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("contact folders listed");
    trace!("out: {out:?}");
    Ok(out)
}
