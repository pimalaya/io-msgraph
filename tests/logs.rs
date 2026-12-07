//! # Logs
//!
//! What the coroutines log: never the credential, nor the query of a link
//! Graph issued, which carries its paging or delta token.

mod common;

use std::sync::Mutex;

use io_msgraph::v1::{
    page::msgraph_page_get,
    rest::{
        batch::{MsgraphBatchRequest, msgraph_batch},
        users::messages::{delta::msgraph_message_delta_from_link, get::msgraph_message_get},
    },
};
use log::{Level, LevelFilter, Log, Metadata, Record};
use secrecy::SecretString;

use crate::common::{IO, json_response, run};

/// Every record logged, rendered.
static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

static CAPTURE: Capture = Capture;

/// The private content every body below carries, never to be logged.
const PRIVATE: &str = "PRIVATE-CONTENT-7f3a";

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

#[test]
fn no_record_holds_the_token_or_a_link_query() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(LevelFilter::Trace);

    let auth = SecretString::from("Bearer hunter2");
    let link = "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=s3cr3t";
    let page = json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#);

    let delta = msgraph_message_delta_from_link(IO, &auth, link, None);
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

    let auth = SecretString::from("Bearer hunter2");
    let link = "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=s3cr3t";
    let body = r#"{
        "value": [],
        "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=n3xtt0ken",
        "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=d3ltat0ken"
    }"#;
    let page = json_response("HTTP/1.1 200 OK", body);

    let delta = msgraph_message_delta_from_link(IO, &auth, link, None);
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

/// No coroutine logs the body it sends: a mail, a message, an event, a
/// contact, a to do task and list, a calendar, a mail and a contact
/// folder, an attachment and a batch call each carry private content;
/// nor does the `Debug` of a batch request show its body or its
/// credential headers.
#[test]
fn no_request_body_is_logged() {
    use io_msgraph::v1::{
        field::MsgraphField,
        rest::users::{
            calendars::{
                MsgraphCalendar, create::msgraph_calendar_create, update::msgraph_calendar_update,
            },
            contact_folders::{
                MsgraphContactFolder, create::msgraph_contact_folder_create,
                update::msgraph_contact_folder_update,
            },
            contacts::{
                MsgraphContact, create::msgraph_contact_create, update::msgraph_contact_update,
            },
            events::{MsgraphEvent, create::msgraph_event_create, update::msgraph_event_update},
            mail_folders::{
                MsgraphMailFolder, create::msgraph_mail_folder_create,
                update::msgraph_mail_folder_update,
            },
            messages::{
                MsgraphMessage, attachments::create::msgraph_attachment_create,
                create::msgraph_message_create, update::msgraph_message_update,
            },
            send_mail::msgraph_mail_send,
            todo::{
                lists::{
                    MsgraphTodoList, create::msgraph_todo_list_create,
                    update::msgraph_todo_list_update,
                },
                tasks::{
                    MsgraphTodoTask, create::msgraph_todo_task_create,
                    update::msgraph_todo_task_update,
                },
            },
        },
    };
    use serde_json::json;

    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(LevelFilter::Trace);

    let auth = SecretString::from("Bearer hunter2");
    let ok = json_response("HTTP/1.1 200 OK", "{}");
    let private = || MsgraphField::Set(String::from(PRIVATE));

    let message = MsgraphMessage {
        subject: Some(PRIVATE.into()),
        ..Default::default()
    };
    let _ = run(msgraph_mail_send(IO, &auth, "me", &message, true), &ok);
    let _ = run(msgraph_message_create(IO, &auth, "me", None, &message), &ok);
    let _ = run(msgraph_message_update(IO, &auth, "me", "M1", &message), &ok);

    let content = PRIVATE.as_bytes();
    let attach = msgraph_attachment_create(IO, &auth, "me", "M1", PRIVATE, content, None);
    let _ = run(attach, &ok);

    let event = MsgraphEvent {
        subject: private(),
        ..Default::default()
    };
    let _ = run(msgraph_event_create(IO, &auth, "me", None, &event), &ok);
    let _ = run(msgraph_event_update(IO, &auth, "me", "E1", &event), &ok);

    let contact = MsgraphContact {
        display_name: private(),
        ..Default::default()
    };
    let _ = run(msgraph_contact_create(IO, &auth, "me", None, &contact), &ok);
    let _ = run(msgraph_contact_update(IO, &auth, "me", "C1", &contact), &ok);

    let task = MsgraphTodoTask {
        title: private(),
        ..Default::default()
    };
    let _ = run(msgraph_todo_task_create(IO, &auth, "me", "L1", &task), &ok);
    let update = msgraph_todo_task_update(IO, &auth, "me", "L1", "T1", &task);
    let _ = run(update, &ok);

    let list = MsgraphTodoList {
        display_name: private(),
        ..Default::default()
    };
    let _ = run(msgraph_todo_list_create(IO, &auth, "me", &list), &ok);
    let _ = run(msgraph_todo_list_update(IO, &auth, "me", "L1", &list), &ok);

    let calendar = MsgraphCalendar {
        name: private(),
        ..Default::default()
    };
    let _ = run(msgraph_calendar_create(IO, &auth, "me", &calendar), &ok);
    let update = msgraph_calendar_update(IO, &auth, "me", "K1", &calendar);
    let _ = run(update, &ok);

    let folder = MsgraphMailFolder {
        display_name: PRIVATE.into(),
        ..Default::default()
    };
    let _ = run(msgraph_mail_folder_create(IO, &auth, "me", &folder), &ok);
    let update = msgraph_mail_folder_update(IO, &auth, "me", "F1", &folder);
    let _ = run(update, &ok);

    let folder = MsgraphContactFolder {
        display_name: PRIVATE.into(),
        ..Default::default()
    };
    let create = msgraph_contact_folder_create(IO, &auth, "me", &folder);
    let _ = run(create, &ok);
    let update = msgraph_contact_folder_update(IO, &auth, "me", "F1", &folder);
    let _ = run(update, &ok);

    let call = MsgraphBatchRequest {
        id: "1".into(),
        method: "PATCH".into(),
        url: "/me/messages/M1".into(),
        headers: [
            ("Content-Type".into(), "application/json".into()),
            ("Authorization".into(), "Bearer b4tchs3cr3t".into()),
        ]
        .into(),
        body: Some(json!({ "subject": PRIVATE })),
        ..Default::default()
    };
    let shown = format!("{call:?}");
    assert!(!shown.contains(PRIVATE), "{shown}");
    assert!(!shown.contains("b4tchs3cr3t"), "{shown}");
    assert!(shown.contains("application/json"), "{shown}");

    let answer = json_response("HTTP/1.1 200 OK", r#"{ "responses": [] }"#);
    let _ = run(msgraph_batch(IO, &auth, &[call]), &answer);

    let records = RECORDS.lock().unwrap();
    let leaked: Vec<&String> = records
        .iter()
        .filter(|line| line.contains(PRIVATE) || line.contains("b4tchs3cr3t"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:#?}");
}
