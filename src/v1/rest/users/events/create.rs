//! Create a Microsoft Graph event (`POST /me/events` or
//! `POST /me/calendars/{id}/events`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-post-events>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::events::MsgraphEvent,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Creates a Microsoft Graph event.
///
/// Creates the event in the default calendar, or in `calendar` when
/// given (a calendar id).
pub async fn msgraph_event_create<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    calendar: Option<&str>,
    event: &MsgraphEvent,
) -> Result<MsgraphSendOutput<MsgraphEvent>, MsgraphSendError> {
    debug!("prepare microsoft graph event creation");
    trace!("calendar: {calendar:?}");
    trace!("event: {event:?}");

    let user = user_path(user_id)?;
    let path = match calendar {
        Some(calendar) => format!("{user}/calendars/{}/events", path_segment(calendar)?),
        None => format!("{user}/events"),
    };
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&path)?;
    let request = MsgraphRequest::post_json(auth, url, event)?;

    let out = msgraph_send(io, request).await?;
    debug!("event created");
    trace!("out: {out:?}");
    Ok(out)
}
