//! # Commands
//!
//! The commands of `MsgraphRun` and `MsgraphRunAsync`: the session's
//! profile on every connection, driven by hand, and the async commands,
//! still on a test catalogue over a canned net module until an async net
//! host serves `ServeAsync<Net, _>` (owner questions, see
//! cairn/changes/two-level-tests).

mod common;

use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

use io_free::{
    buffer::ReadBuffers,
    io::Io,
    pump::{Pump, PumpState},
};
use io_msgraph::v1::{
    client::{MsgraphRunAsync, MsgraphSession},
    rest::users::get::msgraph_user_get,
};
use io_net::{Net, NetYield, connect::NetProfile};
use secrecy::SecretString;

use crate::common::{futures, json_response};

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

/// Every request connects with the session's profile, whatever profile
/// its coroutine asked: the first network request of a command run
/// through the session, driven by hand, is a connect with that profile.
#[test]
fn a_command_connects_with_the_session_profile() {
    let mut session = session("me");
    session.profile = NetProfile(3);

    let run = session.run(Io::<Net>::new(), async |http, auth, user_id| {
        msgraph_user_get(http, auth, user_id).await
    });
    let run = pin!(run);
    let mut buffers = ReadBuffers::new(64, 64 * 1024);
    let mut pump = Pump::<Net, _, _>::new(run, &mut buffers);

    match pump.resume() {
        PumpState::Yielded {
            request: NetYield::Connect(to),
            ..
        } => assert_eq!(to.profile, NetProfile(3)),
        PumpState::Yielded { .. } => panic!("expected a connect"),
        PumpState::Complete(_) => panic!("expected a connect, got the output"),
    }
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
