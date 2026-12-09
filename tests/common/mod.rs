//! # Layer host
//!
//! Shared test helpers: test catalogues over a canned net module
//! ([`net`]), a coroutine run inside io-http's layer on one of them, a run
//! checking that nothing is asked, and HTTP response builders.

#![allow(dead_code)]

pub mod net;

use std::{future::Future, pin::pin};

use io_free::{
    buffer::{ReadBufferNone, ReadBuffers},
    io::Io,
    pump::{Pump, PumpState},
    run::Run,
};
use io_http::{
    coroutine::Http,
    layer::{HttpLayer, http_layer},
};

/// The vocabulary token the coroutines under test run with.
pub const IO: Io<Http> = Io::new();

/// A blocking catalogue over the canned net module.
pub mod blocking {
    io_free::app! {
        net: crate::common::net;
    }
}

/// An asynchronous catalogue over the canned net module.
pub mod futures {
    io_free::app_async! {
        net: crate::common::net;
    }
}

/// Runs `coroutine` inside io-http's layer on a blocking catalogue whose
/// net module hands `response` to the first read and the end of the
/// stream to the next ones; gives the output and the bytes written.
pub fn run<F: Future>(coroutine: F, response: &[u8]) -> (F::Output, Vec<u8>) {
    let mut app = blocking::App::new(&());
    app.buffers = ReadBuffers::new(64, 64 * 1024 * 1024);
    app.modules.net.responses.push_back(response.to_vec());

    let mut layer = HttpLayer::default();
    layer.probe = false;

    let output = app.run(|io| async move {
        let inner = pin!(coroutine);
        http_layer(io, inner, &mut layer).await
    });

    (output, app.modules.net.written)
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
