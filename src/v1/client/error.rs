//! # Microsoft Graph client error
//!
//! [`MsgraphClientError`], the error of every client surface, and how it
//! tells a network failure from a refusal.

use core::{error::Error, fmt};

use alloc::boxed::Box;

use io_http::coroutine::{HttpSendError, http_send_error};

use crate::v1::send::MsgraphSendError;

/// Errors returned by the client surfaces.
///
/// Both variants are transparent: their message and their source are
/// those of the error they hold.
#[derive(Debug)]
pub enum MsgraphClientError {
    /// A coroutine completed with an error: the exchange, Graph's answer
    /// or the request itself.
    Send(MsgraphSendError),
    /// The implementor's own transport failed.
    ///
    /// [`MsgraphClientStd`] answers its network failures to the
    /// coroutine, so they come back in [`Self::Send`]; this variant is for
    /// failures outside any coroutine, such as a JNI upcall or a
    /// runtime-specific socket error.
    ///
    /// [`MsgraphClientStd`]: crate::v1::client::std::MsgraphClientStd
    Transport(Box<dyn Error + Send + Sync>),
}

impl MsgraphClientError {
    /// The HTTP exchange failure this error comes from, if any, whatever
    /// the operation: the connection could not be opened
    /// ([`HttpSendError::Connect`], no byte of the request written), was
    /// lost or interrupted once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for a failure of Graph's own: an API error, a redirect, a
    /// response that does not parse, an argument refused; and `None` for a
    /// request refused before any byte of it was sent
    /// ([`HttpSendError::is_refused`]: a URL scheme other than `http` and
    /// `https`, a URL with no host, a head that cannot be serialised),
    /// which fails the same way when sent again.
    ///
    /// It walks the source chain with io-http's [`http_send_error`], so
    /// that a caller tells a network failure from a refusal without
    /// matching every variant.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        match self {
            Self::Transport(err) => http_send_error(err.as_ref()),
            err => http_send_error(err),
        }
    }
}

impl fmt::Display for MsgraphClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(err) => err.fmt(f),
            Self::Transport(err) => err.fmt(f),
        }
    }
}

impl Error for MsgraphClientError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Send(err) => err.source(),
            Self::Transport(err) => err.source(),
        }
    }
}

impl From<MsgraphSendError> for MsgraphClientError {
    fn from(err: MsgraphSendError) -> Self {
        Self::Send(err)
    }
}
