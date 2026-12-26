//! # Calendar list
//!
//! List Microsoft Graph calendars (`GET /me/calendars`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-calendars>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    rest::users::calendars::MsgraphCalendar,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// One page of calendars.
pub type MsgraphCalendarListResponse = MsgraphPage<MsgraphCalendar>;

/// OData query parameters for listing calendars.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphCalendarListParams<'a> {
    /// Maximum number of calendars per page (`$top`).
    #[serde(rename = "$top")]
    pub top: Option<u32>,
    /// Number of calendars to skip (`$skip`).
    #[serde(rename = "$skip")]
    pub skip: Option<u32>,
    /// Comma-separated properties to return (`$select`).
    #[serde(rename = "$select")]
    pub select: Option<&'a str>,
    /// OData filter expression (`$filter`).
    #[serde(rename = "$filter")]
    pub filter: Option<&'a str>,
}

/// Lists the Microsoft Graph calendars of the user.
///
/// Lists the user's calendars.
pub async fn msgraph_calendar_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    params: &MsgraphCalendarListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphCalendarListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph calendars listing");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/calendars"))?;
    url.query_pairs_mut()
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("calendars listed");
    trace!("out: {out:?}");
    Ok(out)
}
