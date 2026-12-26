//! # Mail folder list
//!
//! List the Microsoft Graph mail folders (`GET /me/mailFolders`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-mailfolders>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::mail_folders::MsgraphMailFolder,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// One page of mail folders.
pub type MsgraphMailFolderListResponse = MsgraphPage<MsgraphMailFolder>;

/// OData query parameters for listing mail folders.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphMailFolderListParams<'a> {
    /// Maximum number of folders per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of folders to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// Whether hidden folders are included in the listing.
    #[serde(rename = "includeHiddenFolders")]
    pub include_hidden_folders: Option<bool>,
}

/// Lists the Microsoft Graph mail folders of a mailbox.
///
/// Lists the top-level mail folders, filtered by the OData
/// `params`.
pub async fn msgraph_mail_folder_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    params: &MsgraphMailFolderListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphMailFolderListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph mail folders listing");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/mailFolders"))?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("mail folders listed");
    trace!("out: {out:?}");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use io_http::rfc3986::query::http_query_serialize;

    use crate::v1::rest::users::mail_folders::list::MsgraphMailFolderListParams;

    #[test]
    fn query_pairs_rename_to_odata_options() {
        let params = MsgraphMailFolderListParams {
            top: Some(10),
            include_hidden_folders: Some(true),
            ..Default::default()
        };

        let pairs = http_query_serialize(&params).unwrap();
        assert!(pairs.contains(&(String::from("$top"), String::from("10"))));
        assert!(pairs.contains(&(String::from("includeHiddenFolders"), String::from("true"))));
        assert_eq!(pairs.len(), 2);
    }
}
