//! # Contact delta
//!
//! Track changes to Microsoft Graph contacts (`GET /me/contacts/delta`
//! or `GET /me/contactFolders/{id}/contacts/delta`).
//!
//! An initial request (no delta link) enumerates every contact and
//! ends with an `@odata.deltaLink`; feeding that link back through
//! [`msgraph_contact_delta_from_link`] returns only what changed since,
//! removals arriving as `@removed`-marked rows. An expired link answers
//! HTTP 410; the consumer falls back to an initial request.
//!
//! <https://learn.microsoft.com/en-us/graph/api/contact-delta>

use alloc::{format, string::String};

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::redact::HttpUrlLog};
use log::{debug, trace};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    rest::users::contacts::MsgraphContact,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of a contacts delta round.
///
/// More pages follow through `next_link`; the round ends when
/// `delta_link` arrives (the token of the next round).
pub type MsgraphContactDeltaResponse = MsgraphPage<MsgraphContactDelta>;

/// One contact row of a delta page: the contact (only its id when the
/// row is a removal), plus the `@removed` marker.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphContactDelta {
    /// The changed contact.
    #[serde(flatten)]
    pub contact: MsgraphContact,
    /// The removal marker, present when the row is a removal.
    #[serde(default, rename = "@removed", skip_serializing_if = "Option::is_none")]
    pub removed: Option<MsgraphRemoved>,
}

/// The `@removed` marker of a delta row.
///
/// <https://learn.microsoft.com/en-us/graph/delta-query-overview>
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct MsgraphRemoved {
    /// `deleted` for a hard delete, `changed` for an item that left
    /// the queried scope.
    #[serde(default)]
    pub reason: String,
}

/// Starts a contacts delta round over the default Contacts folder, or
/// over `folder` when given (a contact folder id).
///
/// `select` trims each row to the named properties (the id always rides
/// along). `max_page_size` asks Graph for at most that many items per
/// page (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]); Graph keeps no memory of it across
/// pages: ask it again on every [`msgraph_contact_delta_from_link`] of
/// the round.
pub async fn msgraph_contact_delta<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    folder: Option<&str>,
    select: Option<&str>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphContactDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contacts delta");
    trace!("folder: {folder:?}");

    let user = user_path(user_id)?;
    let path = match folder {
        Some(folder) => format!(
            "{user}/contactFolders/{}/contacts/delta",
            path_segment(folder)?
        ),
        None => format!("{user}/contacts/delta"),
    };
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    if let Some(select) = select {
        url.query_pairs_mut().append_pair("$select", select);
    }

    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("contacts delta page received");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a contacts delta round from an `@odata.nextLink`, or starts
/// the next round from a saved `@odata.deltaLink`, asking at most
/// `max_page_size` items per page when given.
///
/// The link already carries the folder, the `$select` and the
/// server-issued token, so it is sent as-is through a plain GET. A link
/// off the Microsoft Graph origin is refused.
pub async fn msgraph_contact_delta_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphContactDeltaResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph contacts delta from link");
    trace!("link: {}", HttpUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("contacts delta page received");
    trace!("out: {out:?}");
    Ok(out)
}
