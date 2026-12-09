//! # Commands
//!
//! The commands of `MsgraphRun` and `MsgraphRunAsync` on test catalogues
//! over a canned net module: what they write, the session lent from
//! command to command, and how their errors read.

mod common;

use core::error::Error;

use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

use io_free::{
    net::{NetError, connect::NetProfile},
    run::Run,
};
use io_http::coroutine::HttpSendError;
use io_msgraph::v1::{
    client::{MsgraphRun, MsgraphRunAsync, MsgraphSession},
    page::msgraph_page_get,
    send::MsgraphSendError,
};
use secrecy::SecretString;

use crate::common::{blocking, futures, json_response};

const FOLDER: &str = r#"{ "id": "AAA", "displayName": "Inbox" }"#;
const USER: &str = r#"{ "id": "U1", "userPrincipalName": "a@example.org" }"#;

fn session(user_id: &str) -> MsgraphSession {
    let mut session = MsgraphSession::new(SecretString::from("Bearer t"));
    session.user_id = user_id.into();
    session
}

fn ok(body: &str) -> Vec<u8> {
    json_response("HTTP/1.1 200 OK", body)
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());

    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

fn assert_send<T: Send>(_: T) {}

#[test]
fn a_command_addresses_the_mailbox_owner_with_the_credential() {
    let mut app = blocking::App::new(&());
    app.modules.net.responses.push_back(ok(FOLDER));
    let mut session = session("alice@example.org");

    let folder = app.msgraph_mail_folder_get(&mut session, "inbox");
    assert_eq!(folder.unwrap().response.id, "AAA");

    let written = String::from_utf8(app.modules.net.written).unwrap();
    let head = "GET /v1.0/users/alice@example.org/mailFolders/inbox HTTP/1.1\r\n";
    assert!(written.starts_with(head), "{written}");
    assert!(
        written
            .to_lowercase()
            .contains("authorization: bearer t\r\n"),
        "{written}"
    );
}

/// The session keeps its connection alive from command to command.
#[test]
fn commands_lent_one_session_share_its_connection() {
    let mut app = blocking::App::new(&());
    app.modules.net.responses.extend([ok(USER), ok(FOLDER)]);
    let mut session = session("me");
    session.layer.probe = false;

    app.msgraph_user_get(&mut session).unwrap();
    app.msgraph_mail_folder_get(&mut session, "inbox").unwrap();

    assert_eq!(app.modules.net.connects.len(), 1);
}

/// Every request connects with the session's profile, whatever profile
/// its coroutine asked.
#[test]
fn a_command_connects_with_the_session_profile() {
    let mut app = blocking::App::new(&());
    app.modules.net.responses.push_back(ok(USER));
    let mut session = session("me");
    session.profile = NetProfile(3);

    app.msgraph_user_get(&mut session).unwrap();

    let [connect] = app.modules.net.connects.try_into().unwrap();
    assert_eq!(connect.profile, NetProfile(3));
}

/// A coroutine generic over its response runs through the session, as
/// the commands do.
#[test]
fn a_page_link_is_followed_through_the_session() {
    let mut app = blocking::App::new(&());
    app.modules
        .net
        .responses
        .push_back(ok(r#"{ "value": [1, 2] }"#));
    let mut session = session("me");
    let link = "https://graph.microsoft.com/v1.0/me/messages?$skiptoken=abc";

    let page = app.run(|io| {
        session.run(io, async move |http, auth, _| {
            msgraph_page_get::<_, u32>(http, auth, link, Some(2)).await
        })
    });

    assert_eq!(page.unwrap().response.value, [1, 2]);

    let written = String::from_utf8(app.modules.net.written).unwrap();
    let head = "GET /v1.0/me/messages?$skiptoken=abc HTTP/1.1\r\n";
    assert!(written.starts_with(head), "{written}");
    assert!(
        written
            .to_lowercase()
            .contains("prefer: odata.maxpagesize=2\r\n"),
        "{written}"
    );
}

#[test]
fn a_refused_argument_opens_nothing() {
    let mut app = blocking::App::new(&());
    let mut session = session("..");

    let err = app.msgraph_user_get(&mut session).unwrap_err();

    assert!(matches!(err, MsgraphSendError::InvalidRequest(_)));
    assert!(app.modules.net.connects.is_empty());
}

#[test]
fn a_command_runs_on_an_async_catalogue() {
    let mut app = futures::App::new(&());
    app.modules.net.responses.push_back(ok(USER));
    let mut session = session("me");

    let me = block_on(app.msgraph_user_get(&mut session))
        .unwrap()
        .response;

    assert_eq!(me.user_principal_name.as_deref(), Some("a@example.org"));
}

/// The futures of the async commands move onto a spawned task.
#[test]
fn async_commands_are_send() {
    let mut app = futures::App::new(&());
    let mut session = session("me");

    assert_send(app.msgraph_user_get(&mut session));
    assert_send(app.msgraph_message_list(&mut session, None, &Default::default()));
    assert_send(app.msgraph_batch(&mut session, &[]));
    assert_send(app.msgraph_attachment_create(&mut session, "M1", "a.txt", b"a", None));
}

/// The `Debug` of a session shows no credential.
#[test]
fn session_debug_hides_its_credential() {
    let session = MsgraphSession::new(SecretString::from("Bearer s3cr3t"));
    let debug = format!("{session:?}");

    assert!(!debug.contains("s3cr3t"), "{debug}");
    assert!(debug.contains("\"me\""), "{debug}");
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
