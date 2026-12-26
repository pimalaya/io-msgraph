//! # Message get
//!
//! Get a Microsoft Graph message (`GET /me/messages/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/message-get>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::messages::MsgraphMessage,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Gets a Microsoft Graph message.
///
/// Gets the message `id`, trimmed to the `$select`ed properties and
/// `$expand`ing the given navigation clause when either is passed.
///
/// Internet message headers come back only selected, and extended
/// properties only expanded.
pub async fn msgraph_message_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    select: Option<&str>,
    expand: Option<&str>,
) -> Result<MsgraphSendOutput<MsgraphMessage>, MsgraphSendError> {
    debug!("prepare microsoft graph message retrieval");
    trace!("id: {id:?}");
    trace!("select: {select:?}, expand: {expand:?}");

    let user = user_path(user_id)?;
    let mut url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/messages/{}", path_segment(id)?))?;

    if let Some(select) = select {
        url.query_pairs_mut().append_pair("$select", select);
    }
    if let Some(expand) = expand {
        url.query_pairs_mut().append_pair("$expand", expand);
    }

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("message retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
