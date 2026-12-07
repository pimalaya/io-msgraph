//! # Client traits
//!
//! The operation surfaces over a scripted host: what they ask, how their
//! errors read, and the std client's own settings.

mod scripted;

use core::{error::Error, future::Future, mem};

use io_free::net::NetError;
use io_http::{
    client::HttpClientError,
    coroutine::{HttpOutput, HttpSendError},
    rfc9110::request::HttpRequest,
};
#[cfg(feature = "std")]
use io_msgraph::v1::client::{connect::MsgraphClientOptions, std::MsgraphClientStd};
use io_msgraph::v1::{
    client::{MsgraphClient, MsgraphClientAsync, error::MsgraphClientError},
    send::{MsgraphRequest, MsgraphSendError},
};
use secrecy::SecretString;
use serde_json::Value;

use crate::scripted::{ok, script};

/// A client answering each request with the next canned reply, and
/// keeping the requests it was asked.
struct Scripted {
    replies: Vec<HttpOutput<'static>>,
    requests: Vec<HttpRequest>,
    http_auth: SecretString,
    user_id: String,
}

impl Scripted {
    fn new(user_id: &str, replies: Vec<HttpOutput<'static>>) -> Self {
        Self {
            replies,
            requests: Vec::new(),
            http_auth: SecretString::from("Bearer t"),
            user_id: user_id.into(),
        }
    }
}

impl MsgraphClient for Scripted {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
    where
        F: Future<Output = Result<T, E>>,
        MsgraphClientError: From<E>,
    {
        let run = script(coroutine, mem::take(&mut self.replies));
        let sent = run.requests().into_iter().cloned();
        self.requests.extend(sent);
        Ok(run.output?)
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }

    fn user_id(&self) -> &str {
        &self.user_id
    }
}

#[test]
fn operations_address_the_mailbox_owner_with_the_credential() {
    let reply = ok(br#"{ "id": "AAA", "displayName": "Inbox" }"#);
    let mut client = Scripted::new("alice@example.org", vec![reply]);

    let folder = client.mail_folder_get("inbox").unwrap().response;
    assert_eq!(folder.id, "AAA");

    let [request] = client.requests.try_into().unwrap();
    assert_eq!(
        request.url.as_str(),
        "https://graph.microsoft.com/v1.0/users/alice@example.org/mailFolders/inbox"
    );
    let auth = request
        .headers
        .iter()
        .find(|(name, _)| name == "Authorization");
    assert_eq!(auth.map(|(_, value)| value.as_str()), Some("Bearer t"));
}

#[test]
fn a_page_link_is_followed_with_its_page_size() {
    let reply = ok(br#"{ "value": [1, 2] }"#);
    let mut client = Scripted::new("me", vec![reply]);
    let link = "https://graph.microsoft.com/v1.0/me/messages?$skiptoken=abc";

    let page = client.page_get::<u32>(link, Some(2)).unwrap().response;
    assert_eq!(page.value, [1, 2]);

    let [request] = client.requests.try_into().unwrap();
    assert_eq!(request.url.as_str(), link);
    let prefer = request.headers.iter().find(|(name, _)| name == "Prefer");
    assert_eq!(
        prefer.map(|(_, value)| value.as_str()),
        Some("odata.maxpagesize=2")
    );
}

#[test]
fn a_refused_argument_asks_nothing() {
    let mut client = Scripted::new("..", Vec::new());

    let err = client.user_get().unwrap_err();
    assert!(matches!(
        err,
        MsgraphClientError::Send(MsgraphSendError::InvalidRequest(_))
    ));
    assert!(client.requests.is_empty());
}

#[test]
fn a_network_failure_is_told_from_a_refusal() {
    let lost = MsgraphSendError::Send(HttpSendError::Net(NetError::Interrupted));
    let err = MsgraphClientError::Send(lost);
    assert!(matches!(
        err.http_send_error(),
        Some(HttpSendError::Net(NetError::Interrupted))
    ));

    let transport = HttpClientError::Send(HttpSendError::Connect(NetError::Interrupted));
    let err = MsgraphClientError::Transport(Box::new(transport));
    assert!(matches!(
        err.http_send_error(),
        Some(HttpSendError::Connect(_))
    ));

    let refused = MsgraphSendError::InvalidRequest("no".into());
    assert!(
        MsgraphClientError::Send(refused)
            .http_send_error()
            .is_none()
    );
}

/// No error message repeats the message of an error of its source
/// chain: each level says its own part once, and a caller walking
/// `source()` prints the whole cause.
#[test]
fn no_error_message_repeats_its_source() {
    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let lost = || HttpSendError::Connect(NetError::Eof);
    let url = || url::Url::parse("no url").unwrap_err();

    let errors: Vec<Box<dyn Error>> = vec![
        Box::new(MsgraphSendError::Send(lost())),
        Box::new(MsgraphSendError::SerializeRequest(json())),
        Box::new(MsgraphSendError::ParseResponse(json())),
        Box::new(MsgraphSendError::ParseUrl(url())),
        Box::new(MsgraphClientError::Send(MsgraphSendError::Send(lost()))),
        Box::new(MsgraphClientError::Send(MsgraphSendError::ParseResponse(
            json(),
        ))),
        Box::new(MsgraphClientError::Transport(Box::new(
            HttpClientError::Send(lost()),
        ))),
    ];

    for err in errors {
        let top = err.to_string();
        let mut cur = err.source();

        while let Some(source) = cur {
            assert!(
                !top.contains(&source.to_string()),
                "{top:?} repeats {source}"
            );
            cur = source.source();
        }
    }
}

/// An async client whose transport is never reached.
struct Detached {
    http_auth: SecretString,
}

impl MsgraphClientAsync for Detached {
    async fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
    where
        F: Future<Output = Result<T, E>> + Send,
        T: Send,
        E: Send,
        MsgraphClientError: From<E>,
    {
        drop(coroutine);
        let err = MsgraphSendError::InvalidRequest("detached".into());
        Err(MsgraphClientError::Send(err))
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }

    fn user_id(&self) -> &str {
        "me"
    }
}

fn assert_send<T: Send>(_: T) {}

/// The futures of the async twin move onto a spawned task.
#[test]
fn async_operations_are_send() {
    let mut client = Detached {
        http_auth: SecretString::from("Bearer t"),
    };

    assert_send(client.user_get());
    assert_send(client.message_list(None, &Default::default()));
    assert_send(client.batch(&[]));
    assert_send(client.page_get::<Value>("https://graph.microsoft.com/", None));

    let request = MsgraphRequest::get(
        &SecretString::from("Bearer t"),
        "https://graph.microsoft.com/v1.0/me".parse().unwrap(),
    );
    assert_send(MsgraphClientAsync::raw::<Value>(&mut client, request));
}

/// The std client offers `http/1.1` through ALPN unless the options
/// name protocols of their own, which replace it.
#[cfg(feature = "std")]
#[test]
fn std_client_offers_http11_unless_the_options_name_protocols() {
    let http_auth = SecretString::from("Bearer t");
    let mut client = MsgraphClientStd::new(http_auth.clone(), Default::default());
    assert_eq!(client.http().layer().alpn, ["http/1.1"]);

    let mut opts = MsgraphClientOptions::default();
    opts.tls.rustls.alpn = vec!["h2".to_string()];
    let mut client = MsgraphClientStd::new(http_auth, opts);
    assert_eq!(client.http().layer().alpn, ["h2"]);
}

/// The `Debug` of the std client shows no credential.
#[cfg(feature = "std")]
#[test]
fn std_client_debug_hides_its_credential() {
    let http_auth = SecretString::from("Bearer s3cr3t");
    let client = MsgraphClientStd::new(http_auth, Default::default());
    let debug = format!("{client:?}");

    assert!(!debug.contains("s3cr3t"), "{debug}");
    assert!(debug.contains("\"me\""), "{debug}");
}
