//! Update a Microsoft Graph event (`PATCH /me/events/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/event-update>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::events::MsgraphEvent,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Updates a Microsoft Graph event.
///
/// Patches the event `id` with the set and null fields of `event`.
pub async fn msgraph_event_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    event: &MsgraphEvent,
) -> Result<MsgraphSendOutput<MsgraphEvent>, MsgraphSendError> {
    debug!("prepare microsoft graph event update");
    trace!("id: {id:?}");
    trace!("event: {event:?}");

    let user = user_path(user_id)?;
    let url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/events/{}", path_segment(id)?))?;
    let request = MsgraphRequest::patch_json(http_auth, url, event)?;

    let out = msgraph_send(io, request).await?;
    debug!("event updated");
    trace!("out: {out:?}");
    Ok(out)
}
