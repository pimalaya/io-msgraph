//! List the instances of a Microsoft Graph series
//! (`GET /me/events/{id}/instances`).
//!
//! The occurrences and exceptions of a series master within a window,
//! cancelled occurrences left out.
//!
//! <https://learn.microsoft.com/en-us/graph/api/event-list-instances>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    query::to_query_pairs,
    rest::users::events::list::{MsgraphEventsListParams, MsgraphEventsListResponse},
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Lists the instances of a Microsoft Graph series.
///
/// Lists the instances of the series master `id` between `start` and
/// `end`, ISO 8601 date-times.
pub async fn msgraph_event_instances<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    id: &str,
    start: &str,
    end: &str,
    params: &MsgraphEventsListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphEventsListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph event instances listing");
    trace!("id: {id:?}, start: {start}, end: {end}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/events/{}/instances", path_segment(id)?))?;
    url.query_pairs_mut()
        .append_pair("startDateTime", start)
        .append_pair("endDateTime", end)
        .extend_pairs(to_query_pairs(params));

    let request = MsgraphRequest::get(auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("event instances listed");
    trace!("out: {out:?}");
    Ok(out)
}
