//! # Bindings run by hand
//!
//! The harness of the unit tests of the binding: a capability resumed in
//! the test's thread over a Graph that answers written responses, one per
//! request.

use core::{future::Future, pin::pin, time::Duration};

use alloc::{
    collections::VecDeque,
    format,
    string::{String, ToString},
    vec::Vec,
};

use io_free::{
    buffer::{Handle, ReadBuffer},
    io::Io,
    pump::{Pump, PumpState},
    vocab,
};
use io_net::{NetAnswer, NetOutput, NetYield, connect::NetProfile};
use io_time::{TimeOutput, TimeYield};
use secrecy::SecretString;
use serde_json::Value;

use crate::{pim::MsgraphPimConfig, v1::client::MsgraphSession};

vocab! {
    Hand, HandYield, HandOutput {
        Net(group io_net::net_group),
        Time(group io_time::time_group),
    }
}

pub(crate) const IO: Io<Hand> = Io::new();

/// What the wall clock tells: 2026-11-18T00:00:00Z.
const NOW: Duration = Duration::from_secs(1_794_960_000);

/// Runs `coroutine` over [`Hand`], each connect answered `Handle(0)`,
/// each read the next of `reads`, the wall clock [`NOW`]: its output and
/// what it wrote, with a line in angle brackets for each closing.
pub(crate) fn hand<F: Future>(reads: &[Vec<u8>], coroutine: F) -> (F::Output, String) {
    let (output, written, _) = hand_connects(reads, coroutine);
    (output, written)
}

/// Runs `coroutine` as [`hand`] does: its output, what it wrote and
/// the profile of each connect it asked.
pub(crate) fn hand_connects<F: Future>(
    reads: &[Vec<u8>],
    coroutine: F,
) -> (F::Output, String, Vec<NetProfile>) {
    let coroutine = pin!(coroutine);
    let mut buffer = ReadBuffer::new(16 * 1024, 64 * 1024);
    let mut pump = Pump::<Hand, _, _>::new(coroutine, &mut buffer);
    let mut reads = VecDeque::from_iter(reads.iter());
    let mut written = Vec::new();
    let mut connects = Vec::new();

    let output = loop {
        let (request, mut answer) = match pump.resume() {
            PumpState::Yielded { request, answer } => (request, answer),
            PumpState::Complete(output) => break output,
        };

        match request {
            HandYield::Net(NetYield::Connect(to)) => {
                connects.push(to.profile);
                answer.reply(HandOutput::Net(NetOutput::Connect(Ok(Handle(0)))));
            }
            HandYield::Net(NetYield::Write(params)) => {
                written.extend_from_slice(&params.bytes);
                answer.reply(HandOutput::Net(NetOutput::Write(Ok(()))));
            }
            HandYield::Net(NetYield::Read(params)) => {
                let chunk = reads.pop_front().map(Vec::as_slice).unwrap_or_default();
                let spare = answer.spare(params.handle).expect("read buffer full");
                spare[..chunk.len()].copy_from_slice(chunk);
                answer.filled(params.handle, chunk.len());
            }
            HandYield::Net(NetYield::Close(_)) => {
                written.extend_from_slice(b"<close>\r\n");
                answer.reply(HandOutput::Net(NetOutput::Close(Ok(()))));
            }
            HandYield::Time(TimeYield::Wall(())) => {
                answer.reply(HandOutput::Time(TimeOutput::Wall(NOW)));
            }
            _ => panic!("a binding asks no other request"),
        }
    };

    assert!(reads.is_empty(), "{} reads never asked", reads.len());
    (output, String::from_utf8(written).unwrap(), connects)
}

/// An HTTP response of `status` carrying `body`.
pub(crate) fn http(status: &str, body: Value) -> Vec<u8> {
    let body = body.to_string();
    let len = body.len();
    format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\n\r\n{body}").into_bytes()
}

/// A 200 carrying `body`.
pub(crate) fn ok(body: Value) -> Vec<u8> {
    http("200 OK", body)
}

/// A configuration, and a session lent to it.
pub(crate) fn backend() -> (MsgraphPimConfig, MsgraphSession) {
    let mut session = MsgraphSession::new(SecretString::from("Bearer t"));
    session.layer.probe = false;
    let config = MsgraphPimConfig {
        user_id: String::from("me"),
        alpn: Vec::new(),
        profile: NetProfile::default(),
    };
    (config, session)
}
