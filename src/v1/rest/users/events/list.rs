//! # Event list
//!
//! List Microsoft Graph events (`GET /me/events` or
//! `GET /me/calendars/{id}/events`).
//!
//! The listing returns lone events and series masters, never the
//! occurrences a series expands into; the calendar view and the instances
//! listing do.
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-events>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::{query::http_query_serialize, redact::HttpUrlLog},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::{MsgraphPage, link_url},
    rest::users::events::MsgraphEvent,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// One page of events.
pub type MsgraphEventListResponse = MsgraphPage<MsgraphEvent>;

/// OData query parameters for listing events.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphEventListParams<'a> {
    /// Maximum number of events per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of events to skip (`$skip`).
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
}

/// Lists the Microsoft Graph events of a calendar.
///
/// Lists the events of the default calendar, or of `calendar` when
/// given (a calendar id).
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_event_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    calendar: Option<&str>,
    params: &MsgraphEventListParams<'_>,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphEventListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph events listing");
    trace!("calendar: {calendar:?}");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let path = match calendar {
        Some(calendar) => format!("{user}/calendars/{}/events", path_segment(calendar)?),
        None => format!("{user}/events"),
    };
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("events listed");
    trace!("out: {out:?}");
    Ok(out)
}

/// Continues a listing from an `@odata.nextLink`, sent as-is. A link
/// off the Microsoft Graph origin is refused.
///
/// `max_page_size` asks Graph for at most that many items per page
/// (`Prefer: odata.maxpagesize={size}`, see
/// [`MsgraphRequest::max_page_size`]). Graph keeps no memory of it
/// across pages: ask it again on every page request, the ones built
/// from an `@odata.nextLink` included.
pub async fn msgraph_event_list_from_link<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    link: &str,
    max_page_size: Option<u32>,
) -> Result<MsgraphSendOutput<MsgraphEventListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph events listing from link");
    trace!("link: {}", HttpUrlLog(link));

    let url = link_url(link)?;
    let request = MsgraphRequest::get(http_auth, url).max_page_size_opt(max_page_size);

    let out = msgraph_send(io, request).await?;
    debug!("events listed");
    trace!("out: {out:?}");
    Ok(out)
}
