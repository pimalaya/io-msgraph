//! # Event calendar view
//!
//! List the Microsoft Graph calendar view (`GET /me/calendarView` or
//! `GET /me/calendars/{id}/calendarView`).
//!
//! Every lone event, occurrence and exception within a window, series
//! expanded.
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-list-calendarview>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_serialize};
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::events::list::{MsgraphEventListParams, MsgraphEventListResponse},
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Lists a Microsoft Graph calendar view.
///
/// Lists the view of the default calendar, or of `calendar` when given,
/// between `start` and `end`, ISO 8601 date-times.
pub async fn msgraph_calendar_view<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    calendar: Option<&str>,
    start: &str,
    end: &str,
    params: &MsgraphEventListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphEventListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph calendar view");
    trace!("calendar: {calendar:?}, start: {start}, end: {end}");

    let user = user_path(user_id)?;
    let path = match calendar {
        Some(calendar) => format!("{user}/calendars/{}/calendarView", path_segment(calendar)?),
        None => format!("{user}/calendarView"),
    };
    let mut url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    url.query_pairs_mut()
        .append_pair("startDateTime", start)
        .append_pair("endDateTime", end)
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("calendar view listed");
    trace!("out: {out:?}");
    Ok(out)
}
