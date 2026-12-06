//! What the coroutines log: never the credential, nor the query of a link
//! Graph issued, which carries its paging or delta token.

mod common;

use std::sync::Mutex;

use common::{IO, json_response, run};
use io_http::rfc6750::bearer::HttpAuthBearer;
use io_msgraph::v1::{
    page::msgraph_page_get,
    rest::{
        batch::{MsgraphBatchRequest, msgraph_batch},
        users::messages::{delta::msgraph_messages_delta_from_link, get::msgraph_message_get},
    },
};
use log::{Level, LevelFilter, Log, Metadata, Record};

/// Every record logged, rendered.
static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl Log for Capture {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Trace
    }

    fn log(&self, record: &Record) {
        let line = format!("{}", record.args());
        RECORDS.lock().unwrap().push(line);
    }

    fn flush(&self) {}
}

static CAPTURE: Capture = Capture;

#[test]
fn no_record_holds_the_token_or_a_link_query() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(LevelFilter::Trace);

    let auth = HttpAuthBearer::new("hunter2");
    let link = "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=s3cr3t";
    let page = json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#);

    let delta = msgraph_messages_delta_from_link(IO, &auth, link, None);
    run(delta, &page).0.unwrap();

    let next = msgraph_page_get::<_, serde_json::Value>(IO, &auth, link, Some(5));
    run(next, &page).0.unwrap();

    let message = json_response("HTTP/1.1 200 OK", r#"{ "id": "M1" }"#);
    let get = msgraph_message_get(IO, &auth, "me", "M1", Some("id"), None);
    run(get, &message).0.unwrap();

    let records = RECORDS.lock().unwrap();
    assert!(
        records
            .iter()
            .any(|line| line.contains("/v1.0/me/messages/delta")),
        "{records:#?}"
    );

    for line in records.iter() {
        assert!(!line.contains("hunter2"), "{line}");
        assert!(!line.contains("s3cr3t"), "{line}");
    }
}

/// A page answering both a next link and a delta link, and a batch whose
/// inner request and inner response carry a link, log none of their
/// tokens; nor does the `Debug` a caller prints of the page.
#[test]
fn no_record_holds_the_token_of_a_link_graph_answered() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(LevelFilter::Trace);

    let auth = HttpAuthBearer::new("hunter2");
    let link = "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=s3cr3t";
    let body = r#"{
        "value": [],
        "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=n3xtt0ken",
        "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=d3ltat0ken"
    }"#;
    let page = json_response("HTTP/1.1 200 OK", body);

    let delta = msgraph_messages_delta_from_link(IO, &auth, link, None);
    let out = run(delta, &page).0.unwrap();
    let shown = format!("{out:?}");
    assert!(!shown.contains("n3xtt0ken"), "{shown}");
    assert!(!shown.contains("d3ltat0ken"), "{shown}");
    assert!(shown.contains("/v1.0/me/messages/delta"), "{shown}");

    let next = msgraph_page_get::<_, serde_json::Value>(IO, &auth, link, None);
    run(next, &page).0.unwrap();

    let requests = [MsgraphBatchRequest {
        id: "1".into(),
        method: "GET".into(),
        url: "/me/messages?$skiptoken=b4tcht0ken".into(),
        ..Default::default()
    }];
    let body = r#"{ "responses": [{
        "id": "1",
        "status": 200,
        "body": {
            "value": [],
            "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/messages?$skiptoken=inn3rt0ken"
        }
    }] }"#;
    let answer = json_response("HTTP/1.1 200 OK", body);
    run(msgraph_batch(IO, &auth, &requests), &answer).0.unwrap();

    let records = RECORDS.lock().unwrap();

    for line in records.iter() {
        for token in ["n3xtt0ken", "d3ltat0ken", "b4tcht0ken", "inn3rt0ken"] {
            assert!(!line.contains(token), "{line}");
        }
    }
}
