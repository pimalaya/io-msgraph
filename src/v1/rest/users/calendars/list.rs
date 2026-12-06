//! List Microsoft Graph calendars (`GET /me/calendars`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-calendars>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use serde::Serialize;
use url::Url;

use crate::v1::{
    page::MsgraphPage,
    query::to_query_pairs,
    rest::users::calendars::MsgraphCalendar,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// One page of calendars.
pub type MsgraphCalendarsListResponse = MsgraphPage<MsgraphCalendar>;

/// OData query parameters for listing calendars.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
pub struct MsgraphCalendarsListParams<'a> {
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
pub async fn msgraph_calendars_list<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    params: &MsgraphCalendarsListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphCalendarsListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph calendars listing");
    trace!("params: {params:?}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/calendars"))?;
    url.query_pairs_mut().extend_pairs(to_query_pairs(params));

    let request = MsgraphRequest::get(auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("calendars listed");
    trace!("out: {out:?}");
    Ok(out)
}
