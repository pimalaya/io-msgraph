//! A scripted host for unit tests: each `HttpSend` the coroutine asks is
//! answered with the next canned reply, and kept for the test to look at.

use core::{future::Future, pin::pin};

use alloc::{string::String, vec::Vec};

use io_free::{
    buffer::ReadBuffer,
    pump::{Pump, PumpState},
};
use io_http::{
    coroutine::{Http, HttpOutput, HttpSendError, HttpSendParams, HttpYield},
    rfc9110::{response::HttpResponse, status::HttpStatusCode},
};

/// What a scripted run gave.
pub(crate) struct Run<T> {
    /// The output of the coroutine.
    pub output: T,
    /// The requests the coroutine asked, in order.
    pub asked: Vec<HttpYield>,
}

impl<T> Run<T> {
    /// The parameters of every `HttpSend` asked, in order.
    pub fn sends(&self) -> Vec<&HttpSendParams> {
        self.asked
            .iter()
            .filter_map(|ask| match ask {
                HttpYield::Send(params) => Some(params),
                _ => None,
            })
            .collect()
    }
}

/// Runs `coroutine` against `replies`, then checks every reply was asked.
pub(crate) fn script<F: Future>(coroutine: F, replies: Vec<HttpOutput<'static>>) -> Run<F::Output> {
    let coroutine = pin!(coroutine);
    let mut pump = Pump::<Http, _, _>::new(coroutine, ReadBuffer::new(1, 1));
    let mut replies = replies.into_iter();
    let mut asked = Vec::new();

    let output = loop {
        match pump.resume() {
            PumpState::Yielded { request, answer } => {
                let reply = match (&request, replies.next()) {
                    (HttpYield::Send(_), Some(reply @ HttpOutput::Send(_))) => reply,
                    _ => panic!("no canned reply of the kind asked"),
                };

                asked.push(request);
                answer.reply(reply);
            }
            PumpState::Complete(output) => break output,
        }
    };

    let left = replies.count();
    assert_eq!(left, 0, "{left} replies never asked");

    Run { output, asked }
}

/// A reply to `HttpSend`: a 200 carrying `body`.
pub(crate) fn ok(body: &[u8]) -> HttpOutput<'static> {
    send_with(200, &[], body)
}

/// A reply to `HttpSend`: a response of `status` carrying `headers` and
/// `body`.
pub(crate) fn send_with(status: u16, headers: &[(&str, &str)], body: &[u8]) -> HttpOutput<'static> {
    let response = HttpResponse {
        status: HttpStatusCode(status),
        version: "HTTP/1.1".into(),
        headers: headers
            .iter()
            .map(|(name, value)| (name.to_lowercase(), String::from(*value)))
            .collect(),
        body: body.to_vec(),
    };

    HttpOutput::Send(Ok(response))
}

/// A reply to `HttpSend`: the host failed it.
pub(crate) fn fail(err: HttpSendError) -> HttpOutput<'static> {
    HttpOutput::Send(Err(err))
}
