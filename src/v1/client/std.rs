//! # Microsoft Graph std client
//!
//! [`MsgraphClientStd`], the blocking implementation of [`MsgraphClient`]:
//! io-http's [`HttpClientStd`], an [`HttpLayer`] keeping one connection per
//! origin over pimalaya-stream's [`NetHost`].
//!
//! [`HttpLayer`]: io_http::layer::HttpLayer

use core::{fmt, future::Future};

use alloc::{boxed::Box, string::String, vec::Vec};

use io_http::client::{HttpClient, HttpClientError, HttpClientStd};
use pimalaya_stream::net::NetHost;
use secrecy::SecretString;

use crate::v1::client::{MsgraphClient, connect::MsgraphClientOptions, error::MsgraphClientError};

/// Std-blocking Microsoft Graph client: io-http's [`HttpClientStd`],
/// keeping one connection per origin, plus the bearer credential and the
/// mailbox owner.
///
/// Nothing is sent nor opened when it is built: the connection to Graph
/// opens at the first request, and reopens whenever the server closed it.
pub struct MsgraphClientStd {
    http: HttpClientStd,
    /// The `Authorization` header value added to every request, `Bearer`
    /// and the token.
    pub http_auth: SecretString,
    /// The mailbox owner: `me`, a user id or a principal name.
    pub user_id: String,
}

impl MsgraphClientStd {
    /// Builds a client sending `http_auth` as the `Authorization` header
    /// value of every request (`Bearer` and the token), its connections
    /// opened with the TLS and the proxy of `opts` at the first request.
    pub fn new(http_auth: SecretString, opts: MsgraphClientOptions) -> Self {
        let MsgraphClientOptions {
            tls,
            proxy,
            user_id,
            read_timeout,
        } = opts;

        let alpn = tls.rustls.alpn.clone();
        let mut http = HttpClientStd::new(NetHost::new(tls, proxy));
        http.read_timeout = read_timeout;

        if !alpn.is_empty() {
            http.layer().alpn = alpn;
        }

        Self {
            http,
            http_auth,
            user_id,
        }
    }

    /// Default ALPN list for the TLS handshakes: `["http/1.1"]`, which
    /// the client speaks.
    pub fn default_alpn() -> Vec<String> {
        HttpClientStd::default_alpn()
    }

    /// The HTTP client answering the requests: its layer (ALPN, head
    /// limit, probe) and its read timeout are the Graph client's.
    pub fn http(&mut self) -> &mut HttpClientStd {
        &mut self.http
    }
}

impl MsgraphClient for MsgraphClientStd {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
    where
        F: Future<Output = Result<T, E>>,
        MsgraphClientError: From<E>,
    {
        let coroutine = async { Ok::<_, HttpClientError>(coroutine.await) };

        match self.http.run(coroutine) {
            Ok(output) => Ok(output?),
            Err(err) => Err(MsgraphClientError::Transport(Box::new(err))),
        }
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }

    fn user_id(&self) -> &str {
        &self.user_id
    }
}

impl fmt::Debug for MsgraphClientStd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsgraphClientStd")
            .field("http_auth", &self.http_auth)
            .field("user_id", &self.user_id)
            .finish_non_exhaustive()
    }
}
