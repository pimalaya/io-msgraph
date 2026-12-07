//! # Microsoft Graph client options
//!
//! [`MsgraphClientOptions`], what a client needs to reach Graph: TLS, proxy,
//! mailbox owner and read timeout. No runtime reads them here; they sit
//! behind `std` while io-http gates [`HTTP_READ_TIMEOUT`] on its `net`.

use core::time::Duration;

use alloc::string::String;

use io_http::client::HTTP_READ_TIMEOUT;
use pimalaya_stream::{proxy::Proxy, tls::Tls};

/// Optional settings of a client.
///
/// The default uses the TLS backend default, resolves the proxy from the
/// environment, addresses `me` and waits io-http's [`HTTP_READ_TIMEOUT`] for a
/// read.
#[derive(Clone, Debug)]
pub struct MsgraphClientOptions {
    /// How the connections to Graph are secured. A non-empty
    /// `tls.rustls.alpn` replaces the ALPN protocols offered; empty, the
    /// default, offers `http/1.1`.
    pub tls: Tls,
    /// How the connections reach the API: [`Proxy::System`] resolves it
    /// from the environment, [`Proxy::None`] connects directly.
    pub proxy: Proxy,
    /// The mailbox owner: `me`, a user id or a principal name.
    pub user_id: String,
    /// How long a read waits for Graph, `None` waiting for ever.
    ///
    /// A server gone silent fails the request as lost rather than blocking
    /// it. It bounds the connect, the TLS handshake and each write too.
    pub read_timeout: Option<Duration>,
}

impl Default for MsgraphClientOptions {
    fn default() -> Self {
        Self {
            tls: Tls::default(),
            proxy: Proxy::default(),
            user_id: String::from("me"),
            read_timeout: Some(HTTP_READ_TIMEOUT),
        }
    }
}
