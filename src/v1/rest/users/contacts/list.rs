//! # Contact list
//!
//! List Microsoft Graph contacts (`GET /me/contacts` or
//! `GET /me/contactFolders/{id}/contacts`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-contacts>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::contacts::MsgraphContact,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of contacts.
pub type MsgraphContactListResponse = MsgraphPage<MsgraphContact>;

/// OData query parameters for listing contacts.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphContactListParams<'a> {
    /// Maximum number of contacts per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of contacts to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// OData filter expression (`$filter`).
    #[serde(rename = "$filter")]
    pub filter: Option<&'a str>,
    /// Comma-separated sort properties (`$orderby`).
    #[serde(rename = "$orderby")]
    pub orderby: Option<&'a str>,
    /// Navigation clause to expand (`$expand`).
    #[serde(rename = "$expand")]
    pub expand: Option<&'a str>,
    /// Whether the total count rides along the page (`$count`).
    #[serde(rename = "$count")]
    pub count: Option<bool>,
}

/// Lists the Microsoft Graph contacts of a contact folder.
///
/// Lists contacts in the default Contacts folder, or in `folder`
/// when given (a contact folder id).
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_contact_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    folder: Option<&str>,
    params: &MsgraphContactListParams<'_>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphContactListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contacts listing");
    trace!("folder: {folder:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!("{user}/contactFolders/{}/contacts", path_segment(folder)?),
        None => format!("{user}/contacts"),
    };
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("contacts listed");
    trace!("out: {out:?}");
    Ok(out)
}
