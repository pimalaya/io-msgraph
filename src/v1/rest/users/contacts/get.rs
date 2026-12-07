//! # Contact get
//!
//! Get a Microsoft Graph contact (`GET /me/contacts/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/contact-get>

use alloc::format;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::contacts::MsgraphContact,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        path_segment, user_path,
    },
};

/// Gets a Microsoft Graph contact.
///
/// Gets the contact `id`, `$expand`ing the given navigation clause
/// when one is passed.
///
/// Graph omits extended properties from responses unless the
/// request expands them (e.g. a filtered extended-property
/// expansion).
pub async fn msgraph_contact_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    id: &str,
    expand: Option<&str>,
) -> Result<MsgraphSendOutput<MsgraphContact>, MsgraphSendError> {
    debug!("prepare microsoft graph contact retrieval");
    trace!("id: {id:?}");
    trace!("expand: {expand:?}");

    let user = user_path(user_id)?;
    let mut url =
        Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/contacts/{}", path_segment(id)?))?;

    if let Some(expand) = expand {
        url.query_pairs_mut().append_pair("$expand", expand);
    }

    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("contact retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
