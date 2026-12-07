//! # Layer host
//!
//! Shared test helpers: a coroutine run inside io-http's layer over a
//! network host feeding a canned response, a run checking that nothing
//! is asked, and HTTP response builders.

#![allow(dead_code)]

use std::{future::Future, pin::pin};

use io_free::{
    buffer::{HostBuffers, ReadBufferNone, ReadBuffers},
    io::Io,
    net::{Handle, Net, NetOutput, NetYield},
    pump::{Pump, PumpState},
};
use io_http::{
    coroutine::Http,
    layer::{HttpLayer, http_layer},
};

/// The vocabulary token the coroutines under test run with.
pub const IO: Io<Http> = Io::new();

/// Runs `coroutine` inside io-http's layer, over a network host handing
/// `response` to the first read and the end of the stream to the next
/// ones; gives the output and the bytes written.
pub fn run<F: Future>(coroutine: F, response: &[u8]) -> (F::Output, Vec<u8>) {
    let inner = pin!(coroutine);
    let mut layer = HttpLayer::default();
    layer.probe = false;
    let outer = pin!(http_layer(Io::<Net>::new(), inner, &mut layer));
    let mut buffers = ReadBuffers::new(64, 64 * 1024 * 1024);
    let mut pump = Pump::<Net, _, _>::new(outer, &mut buffers);
    let mut fed = false;
    let mut written = Vec::new();

    let output = loop {
        let (request, mut answer) = match pump.resume() {
            PumpState::Yielded { request, answer } => (request, answer),
            PumpState::Complete(output) => break output,
        };

        match request {
            NetYield::Connect(_) => answer.reply(NetOutput::Connect(Ok(Handle(0)))),
            NetYield::TlsUpgrade(_) => answer.reply(NetOutput::TlsUpgrade(Ok(()))),
            NetYield::Write((_, bytes)) => {
                written.extend_from_slice(&bytes);
                answer.reply(NetOutput::Write(Ok(())));
            }
            NetYield::Close(handle) => {
                answer.buffers().remove(handle);
                answer.reply(NetOutput::Close(Ok(())));
            }
            NetYield::Read((handle, _)) => {
                let mut rest: &[u8] = if fed { &[] } else { response };
                fed = true;

                loop {
                    let spare = answer.spare(handle).expect("read buffer full");
                    let n = spare.len().min(rest.len());
                    spare[..n].copy_from_slice(&rest[..n]);
                    rest = &rest[n..];

                    if rest.is_empty() {
                        answer.filled(handle, n);
                        break;
                    }

                    answer.buffers().filled(handle, n);
                }
            }
        }
    };

    (output, written)
}

/// Runs `coroutine`, which must complete without asking anything.
pub fn refused<F: Future>(coroutine: F) -> F::Output {
    let coroutine = pin!(coroutine);
    let mut pump = Pump::<Http, _, _>::new(coroutine, ReadBufferNone::default());

    match pump.resume() {
        PumpState::Complete(output) => output,
        PumpState::Yielded { .. } => panic!("expected no request"),
    }
}

pub fn json_response(status_line: &str, body: &str) -> Vec<u8> {
    http_response(
        status_line,
        &[
            ("Connection", "keep-alive"),
            ("Content-Type", "application/json"),
        ],
        body.as_bytes(),
    )
}

pub fn text_response(status_line: &str, body: &[u8]) -> Vec<u8> {
    http_response(
        status_line,
        &[("Connection", "keep-alive"), ("Content-Type", "text/plain")],
        body,
    )
}

pub fn empty_response(status_line: &str) -> Vec<u8> {
    http_response(status_line, &[("Connection", "close")], &[])
}

pub fn http_response(status_line: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut response = Vec::new();
    response.extend_from_slice(status_line.as_bytes());
    response.extend_from_slice(b"\r\n");

    for (name, value) in headers {
        response.extend_from_slice(name.as_bytes());
        response.extend_from_slice(b": ");
        response.extend_from_slice(value.as_bytes());
        response.extend_from_slice(b"\r\n");
    }

    response.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
    response.extend_from_slice(body);
    response
}
