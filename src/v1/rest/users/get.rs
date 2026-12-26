//! # User get
//!
//! Get a Microsoft Graph user (`GET /me`, `GET /users/{id}`).
//!
//! <https://learn.microsoft.com/en-us/graph/api/user-get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;
use url::Url;

use crate::v1::{
    rest::users::MsgraphUser,
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send,
        user_path,
    },
};

/// Gets a Microsoft Graph user profile.
///
/// Gets the profile of `user_id` (`me`, a user id or a principal
/// name).
pub async fn msgraph_user_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    user_id: &str,
) -> Result<MsgraphSendOutput<MsgraphUser>, MsgraphSendError> {
    debug!("prepare microsoft graph user retrieval");
    trace!("user_id: {user_id:?}");

    let url = Url::parse(MSGRAPH_API_BASE)?.join(&user_path(user_id)?)?;
    let request = MsgraphRequest::get(http_auth, url);

    let out = msgraph_send(io, request).await?;
    debug!("user retrieved");
    trace!("out: {out:?}");
    Ok(out)
}
