//! # Event instance list
//!
//! List the instances of a Microsoft Graph series
//! (`GET /me/events/{id}/instances`).
//!
//! The occurrences and exceptions of a series master within a window,
//! cancelled occurrences left out.
//!
//! <https://learn.microsoft.com/en-us/graph/api/event-list-instances>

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

/// Lists the instances of a Microsoft Graph series.
///
/// Lists the instances of the series master `id` between `start` and
/// `end`, ISO 8601 date-times.
pub async fn msgraph_event_instance_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    start: &str,
    end: &str,
    params: &MsgraphEventListParams<'_>,
) -> Result<MsgraphSendOutput<MsgraphEventListResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph event instances listing");
    trace!("id: {id:?}, start: {start}, end: {end}");

    let user = user_path(user_id)?;
    let mut url = Url::parse(MSGRAPH_API_BASE)?
        .join(&format!("{user}/events/{}/instances", path_segment(id)?))?;
    url.query_pairs_mut()
        .append_pair("startDateTime", start)
        .append_pair("endDateTime", end)
        .extend_pairs(http_query_serialize(params)?);

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("event instances listed");
    trace!("out: {out:?}");
    Ok(out)
}
