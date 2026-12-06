//! Update a Microsoft Graph calendar (`PATCH /me/calendars/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/calendar-update>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc6750::bearer::HttpAuthBearer};
use log::{debug, trace};
use url::Url;

use crate::v1::{
    rest::users::calendars::MsgraphCalendar,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Updates a Microsoft Graph calendar.
///
/// Patches the calendar `id` with the set and null fields of `calendar`.
pub async fn msgraph_calendar_update<V: Yields<HttpSend>>(
    io: Io<V>,
    auth: &HttpAuthBearer,
    user_id: &str,
    id: &str,
    calendar: &MsgraphCalendar,
) -> Result<MsgraphSendOutput<MsgraphCalendar>, MsgraphSendError> {
    debug!("prepare microsoft graph calendar update");
    trace!("id: {id:?}");
    trace!("calendar: {calendar:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/calendars/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(auth, url, calendar)?;

    let out = msgraph_send(io, request).await?;
    debug!("calendar updated");
    trace!("out: {out:?}");
    Ok(out)
}
