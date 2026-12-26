//! # Calendar get
//!
//! Get a Microsoft Graph calendar (`GET /me/calendars/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/calendar-get>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::calendars::MsgraphCalendar,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Gets a Microsoft Graph calendar.
///
/// Gets the calendar `id`.
pub async fn msgraph_calendar_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
) -> Result<MsgraphSendOutput<MsgraphCalendar>, MsgraphSendError> {
    debug!("prepare microsoft graph calendar retrieval");
    trace!("id: {id:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/calendars/{}", path_segment(id)?))?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("calendar retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
