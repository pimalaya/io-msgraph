//! Send a Microsoft Graph message (`POST /me/sendMail`) in JSON or MIME
//! format; the message is saved to Sent Items.
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-sendmail>

use alloc::{format, vec::Vec};

use base64_codec::codec::Base64Codec;
use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;
use url::Url;

use crate::v1::{
    rest::users::messages::MsgraphMessage,
    send::{
        MSGRAPH_API_BASE, MsgraphNoResponse, MsgraphRequest, MsgraphSendError, MsgraphSendOutput,
        msgraph_send, user_path,
    },
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MsgraphMailSendRequest<'a> {
    message: &'a MsgraphMessage,
    save_to_sent_items: bool,
}

/// Send a message described as a JSON [`MsgraphMessage`].
///
/// Sends `message`, saving it to Sent Items when
/// `save_to_sent_items` is set.
pub async fn msgraph_mail_send<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    message: &MsgraphMessage,
    save_to_sent_items: bool,
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph mail send (json)");
    trace!("message: {message:?}");
    trace!("save_to_sent_items: {save_to_sent_items:?}");

    let url = mail_url(user_id)?;
    let body = MsgraphMailSendRequest {
        message,
        save_to_sent_items,
    };
    let request = MsgraphRequest::post_json(http_auth, url, &body)?;

    let out = msgraph_send(io, request).await?;
    debug!("mail sent (json)");
    trace!("out: {out:?}");
    Ok(out)
}

/// Send a message given as raw RFC 5322 MIME bytes; the MIME is
/// base64-encoded and posted as `text/plain`, as Graph requires.
///
/// Sends the message given as `raw` RFC 5322 MIME bytes.
pub async fn msgraph_mail_send_mime<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
    raw: &[u8],
) -> Result<MsgraphSendOutput<MsgraphNoResponse>, MsgraphSendError> {
    debug!("prepare microsoft graph mail send (mime)");
    trace!("raw len: {}", raw.len());

    let url = mail_url(user_id)?;
    let mut body = Vec::new();
    Base64Codec::default().encode_vec(raw, &mut body);

    let request = MsgraphRequest::post_text(http_auth, url, body);

    let out = msgraph_send(io, request).await?;
    debug!("mail sent (mime)");
    trace!("out: {out:?}");
    Ok(out)
}

fn mail_url(user_id: &str) -> Result<Url, MsgraphSendError> {
    let user = user_path(user_id)?;
    let url = Url::parse(MSGRAPH_API_BASE)?.join(&format!("{user}/sendMail"))?;
    Ok(url)
}
