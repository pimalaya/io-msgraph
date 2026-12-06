//! Create a Microsoft Graph calendar (`POST /me/calendars`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-post-calendars>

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
        user_path,
    },
};

/// Creates a Microsoft Graph calendar.
///
/// Creates the calendar.
pub async fn msgraph_calendar_create<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    calendar: &MsgraphCalendar,
) -> Result<MsgraphSendOutput<MsgraphCalendar>, MsgraphSendError> {
    debug!("prepare microsoft graph calendar creation");
    trace!("calendar: {calendar:?}");

    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/calendars"))?;
    let request = MsgraphRequest::post_json(http_auth, url, calendar)?;

    let out = msgraph_send(io, request).await?;
    debug!("calendar created");
    trace!("out: {out:?}");
    Ok(out)
}
