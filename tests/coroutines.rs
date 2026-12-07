//! # Coroutines
//!
//! In-memory coroutine tests: each coroutine runs against a scripted HTTP
//! response (no network), checking the request it writes and the value it
//! returns.

mod common;
mod scripted;

use core::error::Error;

use std::{sync::LazyLock, time::Duration};

use io_free::net::NetError;
use io_http::{
    coroutine::{HttpSendError, HttpYield},
    rfc3986::query::{HttpQuerySerializeError, http_query_serialize},
    rfc9110::{request::HttpRequestError, send::HTTP_DEFAULT_MAX_BODY_LEN},
    rfc9112::send::Http11SendError,
};
use io_msgraph::v1::{
    field::MsgraphField,
    rest::batch::{MsgraphBatchRequest, MsgraphBatchResponses, msgraph_batch},
    rest::users::{
        contact_folders::{
            MsgraphContactFolder, create::msgraph_contact_folder_create,
            delete::msgraph_contact_folder_delete, list::msgraph_contact_folder_list,
        },
        contacts::{
            MsgraphContact,
            create::msgraph_contact_create,
            delete::msgraph_contact_delete,
            delta::{msgraph_contact_delta, msgraph_contact_delta_from_link},
            list::MsgraphContactListParams,
            list::msgraph_contact_list,
            update::msgraph_contact_update,
        },
        get::msgraph_user_get,
        mail_folders::{
            MsgraphMailFolder, create::msgraph_mail_folder_create,
            delete::msgraph_mail_folder_delete, list::MsgraphMailFolderListParams,
            list::msgraph_mail_folder_list, permanent_delete::msgraph_mail_folder_permanent_delete,
            update::msgraph_mail_folder_update,
        },
        messages::{
            MsgraphEmailAddress, MsgraphMessage,
            attachments::{
                delete::msgraph_attachment_delete, get_raw::msgraph_attachment_get_raw,
                list::msgraph_attachment_list,
            },
            create_mime::msgraph_message_create_mime,
            delta::{
                MsgraphMessageDeltaParams, msgraph_message_delta, msgraph_message_delta_from_link,
                msgraph_message_delta_with_params,
            },
            get::msgraph_message_get,
            get_raw::msgraph_message_get_raw,
            list::MsgraphMessageListParams,
            list::msgraph_message_list,
            r#move::msgraph_message_move,
            update::msgraph_message_update,
        },
        send_mail::msgraph_mail_send_mime,
    },
    send::{
        MSGRAPH_API_BASE, MsgraphRequest, MsgraphSendError, msgraph_send, msgraph_send_bytes,
        parse_api_error, path_segment, user_path,
    },
};
use secrecy::SecretString;
use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::{
    common::{IO, empty_response, http_response, json_response, refused, run, text_response},
    scripted::{fail, ok, script, send_with},
};

/// The credential every request carries, living as long as the
/// coroutines borrowing it.
fn auth() -> &'static SecretString {
    static AUTH: LazyLock<SecretString> = LazyLock::new(|| SecretString::from("Bearer test-token"));
    &AUTH
}

#[test]
fn gets_user() {
    let body = r#"{"id":"abc","displayName":"Alice","mail":"alice@example.com","userPrincipalName":"alice@example.com"}"#;

    let coroutine = msgraph_user_get(IO, auth(), "me");
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(request.starts_with("GET /v1.0/me"));
    assert!(request.contains("Authorization: Bearer test-token"));
    assert_eq!(out.response.mail.as_deref(), Some("alice@example.com"));
}

#[test]
fn mail_folder_list_parses_value() {
    let body = r#"{
        "value": [
            { "id": "AAA", "displayName": "Inbox", "totalItemCount": 71, "unreadItemCount": 70 },
            { "id": "BBB", "displayName": "Archive" }
        ]
    }"#;

    let params = Default::default();
    let coroutine = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(request.starts_with("GET /v1.0/me/mailFolders"));

    assert_eq!(out.response.value.len(), 2);
    assert_eq!(out.response.value[0].id, "AAA");
    assert_eq!(out.response.value[0].display_name, "Inbox");
    assert_eq!(out.response.value[0].total_item_count, Some(71));
    assert_eq!(out.response.value[1].display_name, "Archive");
}

#[test]
fn batch_posts_requests_and_parses_responses() {
    let body = r#"{
        "responses": [
            { "id": "2", "status": 404, "body": { "error": { "code": "ErrorFolderNotFound", "message": "Not found" } } },
            { "id": "1", "status": 200, "headers": { "Content-Type": "application/json" }, "body": { "id": "AAA", "displayName": "Inbox" } }
        ]
    }"#;

    let requests = [
        MsgraphBatchRequest {
            id: "1".into(),
            method: "GET".into(),
            url: "/me/mailFolders/inbox".into(),
            ..Default::default()
        },
        MsgraphBatchRequest {
            id: "2".into(),
            method: "GET".into(),
            url: "/me/mailFolders/archive".into(),
            ..Default::default()
        },
    ];
    let coroutine = msgraph_batch(IO, auth(), &requests);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let mut responses = result.unwrap().response.responses;

    let request = String::from_utf8_lossy(&written);
    assert!(request.starts_with("POST /v1.0/$batch"), "got: {request}");
    assert!(
        request.contains(r#"{"requests":[{"id":"1","method":"GET","url":"/me/mailFolders/inbox"}"#),
        "got: {request}"
    );

    let folder: MsgraphMailFolder = responses.pop().unwrap().parse().unwrap();
    assert_eq!(folder.id, "AAA");

    let err = responses.pop().unwrap().parse::<MsgraphMailFolder>();
    assert!(
        matches!(err, Err(MsgraphSendError::Api(ref err)) if err.status == 404 && err.code == "ErrorFolderNotFound")
    );
}

/// Line breaks and missing padding decode, a stray byte fails.
#[test]
fn batch_response_decodes_base64_bodies_and_retry_after() {
    let body = r#"{
        "responses": [
            { "id": "1", "status": 200, "headers": { "Content-Type": "message/rfc822" }, "body": "U3ViamVjdDogSGkNCg0KSGVsbG8=" },
            { "id": "2", "status": 204, "body": null },
            { "id": "3", "status": 200, "body": "not base64!" },
            { "id": "4", "status": 200, "body": { "id": "AAA" } },
            { "id": "5", "status": 429, "headers": { "Retry-After": "7" }, "body": { "error": { "code": "TooManyRequests", "message": "Throttled" } } },
            { "id": "6", "status": 503, "headers": { "retry-after": "Wed, 21 Oct 2026 07:28:00 GMT" } },
            { "id": "7", "status": 200, "body": "U3ViamVjdDogSGkNCg0K\r\nSGVsbG8" },
            { "id": "8", "status": 200, "body": "U3ViamVjdDogSGkNCg0K*SGVsbG8=" }
        ]
    }"#;

    let responses: MsgraphBatchResponses = serde_json::from_str(body).unwrap();
    let mut responses = responses.responses.into_iter();
    let mut next = || responses.next().unwrap();

    assert_eq!(next().bytes().unwrap(), b"Subject: Hi\r\n\r\nHello");
    assert!(next().bytes().unwrap().is_empty());
    assert!(matches!(
        next().bytes(),
        Err(MsgraphSendError::ParseResponse(_))
    ));
    assert!(matches!(
        next().bytes(),
        Err(MsgraphSendError::ParseResponse(_))
    ));

    let throttled = next();
    assert_eq!(throttled.retry_after(), Some(7));
    let err = throttled.bytes().unwrap_err();
    assert_eq!(err.status(), Some(429));
    assert_eq!(err.retry_after(), Some(Duration::from_secs(7)));
    assert!(err.is_retryable());

    assert_eq!(next().retry_after(), None);

    assert_eq!(next().bytes().unwrap(), b"Subject: Hi\r\n\r\nHello");
    assert!(matches!(
        next().bytes(),
        Err(MsgraphSendError::ParseResponse(_))
    ));
}

#[test]
fn batch_rejects_empty_oversized_and_duplicate_ids() {
    let request = |id: &str| MsgraphBatchRequest {
        id: id.into(),
        method: "GET".into(),
        url: "/me".into(),
        ..Default::default()
    };

    let empty = refused(msgraph_batch(IO, auth(), &[]));
    assert!(matches!(empty, Err(MsgraphSendError::InvalidRequest(_))));

    let oversized: Vec<_> = (0..21).map(|i| request(&i.to_string())).collect();
    let oversized = refused(msgraph_batch(IO, auth(), &oversized));
    assert!(matches!(
        oversized,
        Err(MsgraphSendError::InvalidRequest(_))
    ));

    let duplicate = refused(msgraph_batch(IO, auth(), &[request("1"), request("1")]));
    assert!(matches!(
        duplicate,
        Err(MsgraphSendError::InvalidRequest(_))
    ));
}

#[test]
fn creates_folder_posts_display_name() {
    let body = r#"{ "id": "AAA", "displayName": "todo" }"#;

    let folder = MsgraphMailFolder {
        display_name: "todo".into(),
        ..Default::default()
    };
    let coroutine = msgraph_mail_folder_create(IO, auth(), "me", &folder);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 201 Created", body));

    assert_eq!(result.unwrap().response.id, "AAA");

    let request = String::from_utf8_lossy(&written);
    assert!(request.starts_with("POST /v1.0/me/mailFolders"));
    assert!(
        request.contains("\"displayName\":\"todo\""),
        "got: {request}"
    );
}

#[test]
fn rejects_empty_folder_name() {
    let folder = MsgraphMailFolder {
        display_name: "  ".into(),
        ..Default::default()
    };
    let result = refused(msgraph_mail_folder_create(IO, auth(), "me", &folder));
    assert!(matches!(result, Err(MsgraphSendError::InvalidRequest(_))));
}

#[test]
fn rejects_a_user_id_url_resolution_drops() {
    for user_id in ["", ".", ".."] {
        let user = refused(msgraph_user_get(IO, auth(), user_id));
        assert!(
            matches!(user, Err(MsgraphSendError::InvalidRequest(_))),
            "{user_id:?}"
        );

        let folder = refused(msgraph_mail_folder_delete(IO, auth(), user_id, "AAA"));
        assert!(
            matches!(folder, Err(MsgraphSendError::InvalidRequest(_))),
            "{user_id:?}"
        );
    }
}

#[test]
fn a_token_holding_a_line_break_never_reaches_the_wire() {
    let auth = SecretString::from("Bearer test-token\r\nX-Injected: 1");
    let response = empty_response("HTTP/1.1 204 No Content");

    let coroutine = msgraph_user_get(IO, &auth, "me");
    let (result, written) = run(coroutine, &response);
    let err = result.unwrap_err();
    assert!(matches!(err, MsgraphSendError::InvalidRequest(_)), "{err}");
    assert!(!err.to_string().contains("X-Injected"), "{err}");
    assert!(written.is_empty());

    let coroutine = msgraph_message_get_raw(IO, &auth, "me", "ID123");
    let (result, written) = run(coroutine, &response);
    let err = result.unwrap_err();
    assert!(matches!(err, MsgraphSendError::InvalidRequest(_)), "{err}");
    assert!(written.is_empty());
}

#[test]
fn deletes_folder_issues_delete() {
    let coroutine = msgraph_mail_folder_delete(IO, auth(), "me", "AAA");
    let (result, written) = run(coroutine, &empty_response("HTTP/1.1 204 No Content"));

    result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("DELETE /v1.0/me/mailFolders/AAA"),
        "got: {request}"
    );
}

/// A permanent delete posts an empty JSON object: Graph refuses the call
/// without a body (400) or without its type (400 again).
#[test]
fn permanent_delete_posts_an_empty_object() {
    let coroutine = msgraph_mail_folder_permanent_delete(IO, auth(), "me", "AAA");
    let (result, written) = run(coroutine, &empty_response("HTTP/1.1 204 No Content"));

    result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("POST /v1.0/me/mailFolders/AAA/permanentDelete "),
        "got: {request}"
    );
    assert!(
        request.contains("Content-Type: application/json"),
        "got: {request}"
    );
    assert!(request.ends_with("\r\n\r\n{}"), "got: {request}");
}

/// Unset params do not appear.
#[test]
fn message_list_builds_odata_query() {
    let params = MsgraphMessageListParams {
        top: Some(2),
        select: Some("id,subject,isRead"),
        orderby: Some("receivedDateTime desc"),
        ..Default::default()
    };

    let coroutine = msgraph_message_list(IO, auth(), "me", Some("inbox"), &params, None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("/v1.0/me/mailFolders/inbox/messages"));
    assert!(request.contains("%24top=2"));
    assert!(request.contains("%24select=id%2Csubject%2CisRead"));
    assert!(request.contains("%24orderby=receivedDateTime+desc"));
    assert!(!request.contains("%24skip"));
    assert!(!request.contains("%24filter"));
    assert!(!request.contains("%24expand"));
}

#[test]
fn message_list_expands_an_extended_property() {
    let body = r#"{
        "value": [
            {
                "id": "MSG1",
                "singleValueExtendedProperties": [
                    { "id": "Integer 0xe08", "value": "48213" }
                ]
            },
            { "id": "MSG2" }
        ]
    }"#;
    let params = MsgraphMessageListParams {
        expand: Some("singleValueExtendedProperties($filter=id eq 'Integer 0x0E08')"),
        ..Default::default()
    };

    let coroutine = msgraph_message_list(IO, auth(), "me", Some("inbox"), &params, None);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let value = result.unwrap().response.value;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains(
            "%24expand=singleValueExtendedProperties%28%24filter%3Did+eq+%27Integer+0x0E08%27%29"
        ),
        "got: {request}"
    );
    assert_eq!(value[0].single_value_extended_properties[0].value, "48213");
    assert!(value[1].single_value_extended_properties.is_empty());
}

#[test]
fn message_list_selects_internet_message_headers() {
    let body = r#"{
        "@odata.context": "https://graph.microsoft.com/v1.0/$metadata#users('USER1')/mailFolders('inbox')/messages(internetMessageHeaders)",
        "value": [
            {
                "@odata.etag": "W/\"CQAAABYAAAC4ofQHEIqCSbQPot83AFcbAAAnjjuZ\"",
                "id": "MSG1",
                "internetMessageHeaders": [
                    { "name": "Received", "value": "from mx2.example.org by mx1.example.com; Thu, 6 Aug 2026 10:00:02 +0000" },
                    { "name": "Received", "value": "from [192.0.2.1] by mx2.example.org; Thu, 6 Aug 2026 10:00:01 +0000" },
                    { "name": "Subject", "value": "=?UTF-8?Q?caf=C3=A9?=" },
                    { "name": "Message-ID", "value": "<1@example.org>" }
                ]
            },
            {
                "@odata.etag": "W/\"CQAAABYAAAC4ofQHEIqCSbQPot83AFcbAAAnjjuY\"",
                "id": "MSG2"
            },
            {
                "@odata.etag": "W/\"CQAAABYAAAC4ofQHEIqCSbQPot83AFcbAAAnjjuX\"",
                "id": "MSG3",
                "internetMessageHeaders": null
            }
        ]
    }"#;
    let params = MsgraphMessageListParams {
        select: Some("id,internetMessageHeaders"),
        ..Default::default()
    };

    let coroutine = msgraph_message_list(IO, auth(), "me", Some("inbox"), &params, None);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let value = result.unwrap().response.value;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains("%24select=id%2CinternetMessageHeaders"),
        "got: {request}"
    );

    let fields: Vec<(&str, &str)> = value[0]
        .internet_message_headers
        .iter()
        .map(|header| (header.name.as_str(), header.value.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            (
                "Received",
                "from mx2.example.org by mx1.example.com; Thu, 6 Aug 2026 10:00:02 +0000"
            ),
            (
                "Received",
                "from [192.0.2.1] by mx2.example.org; Thu, 6 Aug 2026 10:00:01 +0000"
            ),
            ("Subject", "=?UTF-8?Q?caf=C3=A9?="),
            ("Message-ID", "<1@example.org>"),
        ]
    );
    assert!(value[1].internet_message_headers.is_empty());
    assert!(value[2].internet_message_headers.is_empty(), "null as none");
}

#[test]
fn message_delta_parses_changes_and_removals() {
    let body = r#"{
        "value": [
            {
                "id": "MSG1",
                "subject": "hello",
                "isRead": false,
                "receivedDateTime": "2026-08-06T10:00:00Z",
                "parentFolderId": "INBOX1",
                "from": { "emailAddress": { "name": "Alice", "address": "alice@example.com" } }
            },
            { "id": "MSG2", "@removed": { "reason": "deleted" } }
        ],
        "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=abc"
    }"#;

    let coroutine = msgraph_message_delta(IO, auth(), "me", None, None, None);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/messages/delta"),
        "got: {request}"
    );

    assert_eq!(out.response.value.len(), 2);
    let changed = &out.response.value[0];
    assert_eq!(changed.message.id, "MSG1");
    assert_eq!(changed.message.subject.as_deref(), Some("hello"));
    assert_eq!(changed.message.is_read, Some(false));
    assert_eq!(
        changed.message.received_date_time.as_deref(),
        Some("2026-08-06T10:00:00Z")
    );
    assert_eq!(changed.message.parent_folder_id.as_deref(), Some("INBOX1"));
    assert_eq!(
        changed
            .message
            .from
            .as_ref()
            .and_then(|from| from.email_address.address.as_deref()),
        Some("alice@example.com")
    );
    assert!(changed.removed.is_none());

    let removed = &out.response.value[1];
    assert_eq!(removed.message.id, "MSG2");
    assert_eq!(removed.removed.as_ref().unwrap().reason, "deleted");

    assert_eq!(
        out.response.next_link.as_deref(),
        Some("https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=abc")
    );
    assert!(out.response.delta_link.is_none());
}

#[test]
fn message_delta_from_link_closes_round_with_delta_link() {
    let body = r#"{
        "value": [],
        "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=xyz"
    }"#;

    let link = "https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=abc";
    let coroutine = msgraph_message_delta_from_link(IO, auth(), link, None);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains("/v1.0/me/messages/delta"),
        "got: {request}"
    );
    assert!(request.contains("skiptoken=abc"), "got: {request}");

    assert!(out.response.value.is_empty());
    assert!(out.response.next_link.is_none());
    assert_eq!(
        out.response.delta_link.as_deref(),
        Some("https://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=xyz")
    );
}

#[test]
fn message_delta_builds_folder_scoped_url_with_select() {
    let coroutine = msgraph_message_delta(
        IO,
        auth(),
        "me",
        Some("inbox"),
        Some("id,subject,isRead"),
        None,
    );
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/mailFolders/inbox/messages/delta"),
        "got: {request}"
    );
    assert!(
        request.contains("%24select=id%2Csubject%2CisRead"),
        "got: {request}"
    );
}

#[test]
fn message_delta_addresses_explicit_user() {
    let coroutine = msgraph_message_delta(IO, auth(), "USER1", None, None, None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/users/USER1/messages/delta"),
        "got: {request}"
    );
}

/// The page size is a header, never a query option.
#[test]
fn message_delta_prefers_page_size_on_first_and_next_requests() {
    let params = MsgraphMessageDeltaParams {
        select: Some("id,subject,receivedDateTime"),
        filter: Some("receivedDateTime ge 2026-01-01T00:00:00Z"),
        expand: Some("singleValueExtendedProperties($filter=id eq 'Integer 0x0E08')"),
        max_page_size: Some(1000),
    };
    let coroutine = msgraph_message_delta_with_params(IO, auth(), "me", Some("inbox"), &params);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/mailFolders/inbox/messages/delta?"),
        "got: {request}"
    );
    assert!(
        request.contains("%24select=id%2Csubject%2CreceivedDateTime"),
        "got: {request}"
    );
    assert!(
        request.contains("%24filter=receivedDateTime+ge+2026-01-01T00%3A00%3A00Z"),
        "got: {request}"
    );
    assert!(
        request.contains("%24expand=singleValueExtendedProperties"),
        "got: {request}"
    );
    assert!(!request.contains("max_page_size"), "got: {request}");
    assert!(
        request.contains("\r\nPrefer: odata.maxpagesize=1000\r\n"),
        "got: {request}"
    );

    let link =
        "https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages/delta?$skiptoken=abc";
    let coroutine = msgraph_message_delta_from_link(IO, auth(), link, Some(1000));
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("skiptoken=abc"), "got: {request}");
    assert!(
        request.contains("\r\nPrefer: odata.maxpagesize=1000\r\n"),
        "got: {request}"
    );
}

/// The first request of a round started without params asks the page
/// size given last, as every coroutine whose master had the builder.
#[test]
fn message_delta_takes_the_page_size_last() {
    let coroutine = msgraph_message_delta(IO, auth(), "me", None, None, Some(25));
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/messages/delta"),
        "got: {request}"
    );
    assert!(
        request.contains("\r\nPrefer: odata.maxpagesize=25\r\n"),
        "got: {request}"
    );
}

#[test]
fn message_delta_prefers_nothing_unless_asked() {
    let coroutine = msgraph_message_delta(IO, auth(), "me", Some("inbox"), Some("id"), None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(!request.contains("Prefer:"), "got: {request}");
    assert!(!request.contains("%24filter"), "got: {request}");

    let link = "https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=abc";
    let coroutine = msgraph_message_delta_from_link(IO, auth(), link, None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(!request.contains("Prefer:"), "got: {request}");
}

#[test]
fn contact_and_event_delta_prefer_page_size_when_asked() {
    use io_msgraph::v1::rest::users::events::delta::msgraph_event_delta_from_link;

    let contacts = msgraph_contact_delta(IO, auth(), "me", None, Some("id"), Some(500));
    let (result, written) = run(
        contacts,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains("\r\nPrefer: odata.maxpagesize=500\r\n"),
        "got: {request}"
    );

    let link = "https://graph.microsoft.com/v1.0/me/calendarView/delta?$skiptoken=abc";
    let events = msgraph_event_delta_from_link(IO, auth(), link, Some(200));
    let (result, written) = run(
        events,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains("\r\nPrefer: odata.maxpagesize=200\r\n"),
        "got: {request}"
    );
}

#[test]
fn updates_message_patches_is_read() {
    let body = r#"{ "id": "ID1", "isRead": true }"#;

    let patch = MsgraphMessage {
        is_read: Some(true),
        ..Default::default()
    };
    let coroutine = msgraph_message_update(IO, auth(), "me", "ID1", &patch);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));

    assert_eq!(result.unwrap().response.is_read, Some(true));

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("PATCH /v1.0/me/messages/ID1"),
        "got: {request}"
    );
    assert!(request.contains("\"isRead\":true"), "got: {request}");
}

#[test]
fn move_posts_destination_id() {
    let body = r#"{ "id": "NEW" }"#;

    let coroutine = msgraph_message_move(IO, auth(), "me", "ID1", "archive");
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 201 Created", body));

    assert_eq!(result.unwrap().response.id, "NEW");

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("/v1.0/me/messages/ID1/move"));
    assert!(
        request.contains("\"destinationId\":\"archive\""),
        "got: {request}"
    );
}

#[test]
fn message_get_selects_and_expands_only_when_asked() {
    let body = r#"{
        "@odata.context": "https://graph.microsoft.com/v1.0/$metadata#users('USER1')/messages(internetMessageHeaders)/$entity",
        "@odata.etag": "W/\"FwAAABYAAAC4ofQHEIqCSbQPot83AFcbAAAW/0tB\"",
        "id": "MSG1",
        "internetMessageHeaders": [
            { "name": "MIME-Version", "value": "1.0" },
            { "name": "Content-Type", "value": "multipart/report" }
        ]
    }"#;

    let coroutine = msgraph_message_get(
        IO,
        auth(),
        "me",
        "MSG1",
        Some("internetMessageHeaders"),
        Some("x"),
    );
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let message = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with(
            "GET /v1.0/me/messages/MSG1?%24select=internetMessageHeaders&%24expand=x "
        ),
        "got: {request}"
    );
    assert_eq!(message.internet_message_headers.len(), 2);
    assert_eq!(message.internet_message_headers[1].name, "Content-Type");
    assert_eq!(
        message.internet_message_headers[1].value,
        "multipart/report"
    );

    let coroutine = msgraph_message_get(IO, auth(), "me", "MSG1", None, None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "id": "MSG1" }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/messages/MSG1 "),
        "got: {request}"
    );
}

#[test]
fn message_get_raw_returns_mime_bytes() {
    let mime = b"From: a@b.c\r\nSubject: hi\r\n\r\nbody\r\n";

    let coroutine = msgraph_message_get_raw(IO, auth(), "me", "ID123");
    let (result, written) = run(coroutine, &text_response("HTTP/1.1 200 OK", mime));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("/v1.0/me/messages/ID123/$value"));
    assert_eq!(out.response, mime);
}

/// The body is the base64 (standard) of the MIME, as Graph requires.
#[test]
fn send_mail_mime_base64_encodes_body() {
    let mime = b"From: a@b.c\r\nSubject: hi\r\n\r\nbody";

    let coroutine = msgraph_mail_send_mime(IO, auth(), "me", mime);
    let (result, written) = run(coroutine, &empty_response("HTTP/1.1 202 Accepted"));
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("POST /v1.0/me/sendMail"));
    assert!(request.contains("Content-Type: text/plain"));
    let expected = "RnJvbTogYUBiLmMNClN1YmplY3Q6IGhpDQoNCmJvZHk=";
    assert!(request.contains(expected));
}

#[test]
fn api_error_envelope_is_surfaced() {
    let body =
        r#"{ "error": { "code": "ErrorItemNotFound", "message": "The folder does not exist." } }"#;

    let params = Default::default();
    let coroutine = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let (result, _) = run(coroutine, &json_response("HTTP/1.1 404 Not Found", body));

    match result.unwrap_err() {
        MsgraphSendError::Api(err) => {
            assert_eq!(err.status, 404);
            assert_eq!(err.code, "ErrorItemNotFound");
            assert_eq!(err.message, "The folder does not exist.");
        }
        err => panic!("unexpected error: {err:?}"),
    }
}

#[test]
fn an_api_error_carries_what_its_headers_ask() {
    let body = r#"{ "error": { "code": "TooManyRequests", "message": "Slow down.",
        "innerError": { "request-id": "from-the-body", "date": "2026-11-13T10:00:00" } } }"#;
    let throttled = http_response(
        "HTTP/1.1 429 Too Many Requests",
        &[
            ("Connection", "close"),
            ("Retry-After", "17"),
            ("request-id", "9f1c2d3e"),
        ],
        body.as_bytes(),
    );

    let params = Default::default();
    let coroutine = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let err = run(coroutine, &throttled).0.unwrap_err();

    assert_eq!(err.retry_after(), Some(Duration::from_secs(17)));
    assert!(err.is_throttled());
    let api = err.api().unwrap();
    assert_eq!(api.method, "GET");
    assert_eq!(api.request_id.as_deref(), Some("9f1c2d3e"));

    let challenge = r#"Bearer realm="", error="insufficient_claims", claims="eyJhY2Nlc3M""#;
    let unauthorized = http_response(
        "HTTP/1.1 401 Unauthorized",
        &[
            ("Connection", "keep-alive"),
            ("WWW-Authenticate", challenge),
            ("Retry-After", "Wed, 21 Oct 2026 07:28:00 GMT"),
        ],
        body.as_bytes(),
    );

    let params = Default::default();
    let coroutine = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let err = run(coroutine, &unauthorized).0.unwrap_err();

    let api = err.api().unwrap();
    assert_eq!(api.www_authenticate.as_deref(), Some(challenge));
    assert_eq!(api.request_id.as_deref(), Some("from-the-body"));
    assert_eq!(api.retry_after, None);
    assert!(!err.is_retryable());
}

#[test]
fn a_response_carries_its_headers() {
    let answered = http_response(
        "HTTP/1.1 200 OK",
        &[
            ("Connection", "keep-alive"),
            ("Preference-Applied", "odata.maxpagesize=5"),
        ],
        br#"{ "value": [] }"#,
    );

    let params = Default::default();
    let coroutine = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let out = run(coroutine, &answered).0.unwrap();

    let applied = out
        .headers
        .iter()
        .find(|(name, _)| name == "preference-applied");
    assert_eq!(
        applied.map(|(_, value)| value.as_str()),
        Some("odata.maxpagesize=5")
    );
}

#[test]
fn parse_api_error_falls_back_on_missing_message_and_non_json() {
    let (status, code, message) =
        parse_api_error(404, br#"{ "error": { "code": "ErrorItemNotFound" } }"#);
    assert_eq!(status, 404);
    assert_eq!(code, "ErrorItemNotFound");
    assert_eq!(message, "unknown Microsoft Graph API error");

    let (status, code, message) = parse_api_error(502, b"upstream failure");
    assert_eq!(status, 502);
    assert_eq!(code, "unknown");
    assert_eq!(message, "upstream failure");
}

#[test]
fn updates_folder_patches_display_name() {
    let body = r#"{ "id": "AAA", "displayName": "renamed" }"#;

    let folder = MsgraphMailFolder {
        display_name: "renamed".into(),
        ..Default::default()
    };
    let coroutine = msgraph_mail_folder_update(IO, auth(), "me", "AAA", &folder);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));

    assert_eq!(result.unwrap().response.display_name, "renamed");

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("PATCH /v1.0/me/mailFolders/AAA"),
        "got: {request}"
    );
    assert!(
        request.contains("\"displayName\":\"renamed\""),
        "got: {request}"
    );
}

#[test]
fn create_mime_base64_encodes_to_messages() {
    let mime = b"From: a@b.c\r\nSubject: hi\r\n\r\nbody";
    let body = r#"{ "id": "DRAFT1", "isDraft": true }"#;

    let coroutine = msgraph_message_create_mime(IO, auth(), "me", None, mime);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 201 Created", body));

    assert_eq!(result.unwrap().response.id, "DRAFT1");

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("POST /v1.0/me/messages"),
        "got: {request}"
    );
    assert!(request.contains("Content-Type: text/plain"));
    let expected = "RnJvbTogYUBiLmMNClN1YmplY3Q6IGhpDQoNCmJvZHk=";
    assert!(request.contains(expected), "got: {request}");
}

#[test]
fn lists_message_attachments() {
    let body = r#"{
        "value": [
            { "id": "ATT1", "name": "report.pdf", "contentType": "application/pdf", "size": 1024 }
        ]
    }"#;

    let coroutine = msgraph_attachment_list(IO, auth(), "me", "ID1");
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/messages/ID1/attachments"),
        "got: {request}"
    );
    assert_eq!(out.response.value.len(), 1);
    assert_eq!(out.response.value[0].name.as_deref(), Some("report.pdf"));
    assert_eq!(out.response.value[0].size, Some(1024));
}

#[test]
fn attachment_get_raw_returns_bytes() {
    let content = b"%PDF-1.7 ...";

    let coroutine = msgraph_attachment_get_raw(IO, auth(), "me", "ID1", "ATT1");
    let (result, written) = run(coroutine, &text_response("HTTP/1.1 200 OK", content));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains("/v1.0/me/messages/ID1/attachments/ATT1/$value"),
        "got: {request}"
    );
    assert_eq!(out.response, content);
}

#[test]
fn deletes_attachment_issues_delete() {
    let coroutine = msgraph_attachment_delete(IO, auth(), "me", "ID1", "ATT1");
    let (result, written) = run(coroutine, &empty_response("HTTP/1.1 204 No Content"));

    result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("DELETE /v1.0/me/messages/ID1/attachments/ATT1"),
        "got: {request}"
    );
}

#[test]
fn contact_folder_list_parses_value() {
    let body = r#"{
        "value": [
            { "id": "AAA", "displayName": "Contacts" },
            { "id": "BBB", "displayName": "Work", "parentFolderId": "AAA" }
        ]
    }"#;

    let params = Default::default();
    let coroutine = msgraph_contact_folder_list(IO, auth(), "me", &params);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(request.starts_with("GET /v1.0/me/contactFolders"));

    assert_eq!(out.response.value.len(), 2);
    assert_eq!(out.response.value[0].id, "AAA");
    assert_eq!(out.response.value[0].display_name, "Contacts");
    assert_eq!(
        out.response.value[1].parent_folder_id.as_deref(),
        Some("AAA")
    );
}

#[test]
fn creates_contact_folder_posts_display_name() {
    let body = r#"{ "id": "AAA", "displayName": "friends" }"#;

    let folder = MsgraphContactFolder {
        display_name: "friends".into(),
        ..Default::default()
    };
    let coroutine = msgraph_contact_folder_create(IO, auth(), "me", &folder);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 201 Created", body));

    assert_eq!(result.unwrap().response.id, "AAA");

    let request = String::from_utf8_lossy(&written);
    assert!(request.starts_with("POST /v1.0/me/contactFolders"));
    assert!(
        request.contains("\"displayName\":\"friends\""),
        "got: {request}"
    );
}

#[test]
fn rejects_empty_contact_folder_name() {
    let folder = MsgraphContactFolder {
        display_name: "  ".into(),
        ..Default::default()
    };
    let result = refused(msgraph_contact_folder_create(IO, auth(), "me", &folder));
    assert!(matches!(result, Err(MsgraphSendError::InvalidRequest(_))));
}

#[test]
fn deletes_contact_folder_issues_delete() {
    let coroutine = msgraph_contact_folder_delete(IO, auth(), "me", "AAA");
    let (result, written) = run(coroutine, &empty_response("HTTP/1.1 204 No Content"));

    result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("DELETE /v1.0/me/contactFolders/AAA"),
        "got: {request}"
    );
}

/// Unset params do not appear.
#[test]
fn contact_list_builds_odata_query() {
    let params = MsgraphContactListParams {
        top: Some(5),
        select: Some("id,displayName,emailAddresses"),
        orderby: Some("displayName"),
        ..Default::default()
    };

    let coroutine = msgraph_contact_list(IO, auth(), "me", Some("AAA"), &params, None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("/v1.0/me/contactFolders/AAA/contacts"));
    assert!(request.contains("%24top=5"));
    assert!(request.contains("%24select=id%2CdisplayName%2CemailAddresses"));
    assert!(request.contains("%24orderby=displayName"));
    assert!(!request.contains("%24skip"));
    assert!(!request.contains("%24filter"));
}

#[test]
fn contact_delta_parses_changes_and_removals() {
    let body = r#"{
        "value": [
            { "id": "CT1", "givenName": "Alice" },
            { "id": "CT2", "@removed": { "reason": "deleted" } }
        ],
        "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/contacts/delta?$deltatoken=xyz"
    }"#;

    let coroutine = msgraph_contact_delta(IO, auth(), "me", Some("AAA"), Some("id"), None);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.contains("/v1.0/me/contactFolders/AAA/contacts/delta"),
        "got: {request}"
    );
    assert!(request.contains("%24select=id"), "got: {request}");

    assert_eq!(out.response.value.len(), 2);
    assert_eq!(out.response.value[0].contact.id, "CT1");
    assert!(out.response.value[0].removed.is_none());
    assert_eq!(out.response.value[1].contact.id, "CT2");
    assert_eq!(
        out.response.value[1].removed.as_ref().unwrap().reason,
        "deleted"
    );
    assert_eq!(
        out.response.delta_link.as_deref(),
        Some("https://graph.microsoft.com/v1.0/me/contacts/delta?$deltatoken=xyz")
    );
}

/// The link carries the folder, the select and the token, so none of
/// them are rebuilt.
#[test]
fn contact_delta_from_link_requests_it_verbatim() {
    let link =
        "https://graph.microsoft.com/v1.0/me/contactFolders('AAA')/contacts/delta?$deltatoken=xyz";
    let coroutine = msgraph_contact_delta_from_link(IO, auth(), link, None);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(request.contains("/contacts/delta"), "got: {request}");
    assert!(request.contains("deltatoken=xyz"), "got: {request}");
}

/// Unset fields do not appear in the JSON body.
#[test]
fn creates_contact_posts_email_addresses() {
    let body = r#"{ "id": "CT1", "givenName": "Alice" }"#;

    let contact = MsgraphContact {
        given_name: MsgraphField::Set("Alice".into()),
        email_addresses: MsgraphField::Set(vec![MsgraphEmailAddress {
            name: Some("Alice".into()),
            address: Some("alice@example.com".into()),
        }]),
        ..Default::default()
    };
    let coroutine = msgraph_contact_create(IO, auth(), "me", None, &contact);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 201 Created", body));

    assert_eq!(result.unwrap().response.id, "CT1");

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("POST /v1.0/me/contacts"),
        "got: {request}"
    );
    assert!(
        request.contains("\"givenName\":\"Alice\""),
        "got: {request}"
    );
    assert!(
        request.contains(
            "\"emailAddresses\":[{\"name\":\"Alice\",\"address\":\"alice@example.com\"}]"
        ),
        "got: {request}"
    );
    assert!(!request.contains("\"surname\""), "got: {request}");
}

#[test]
fn updates_contact_patches_given_name() {
    let body = r#"{ "id": "CT1", "givenName": "Bob" }"#;

    let patch = MsgraphContact {
        given_name: MsgraphField::Set("Bob".into()),
        ..Default::default()
    };
    let coroutine = msgraph_contact_update(IO, auth(), "me", "CT1", &patch);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));

    assert_eq!(result.unwrap().response.given_name.as_deref(), Some("Bob"));

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("PATCH /v1.0/me/contacts/CT1"),
        "got: {request}"
    );
    assert!(request.contains("\"givenName\":\"Bob\""), "got: {request}");
}

#[test]
fn deletes_contact_issues_delete() {
    let coroutine = msgraph_contact_delete(IO, auth(), "me", "CT1");
    let (result, written) = run(coroutine, &empty_response("HTTP/1.1 204 No Content"));

    result.unwrap();

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("DELETE /v1.0/me/contacts/CT1"),
        "got: {request}"
    );
}

#[test]
fn query_pairs_rename_to_odata_options() {
    let params = MsgraphMailFolderListParams {
        top: Some(10),
        include_hidden_folders: Some(true),
        ..Default::default()
    };

    let pairs = http_query_serialize(&params).unwrap();
    assert!(pairs.contains(&(String::from("$top"), String::from("10"))));
    assert!(pairs.contains(&(String::from("includeHiddenFolders"), String::from("true"))));
    assert_eq!(pairs.len(), 2);
}

#[test]
fn calendar_list_parses_value() {
    use io_msgraph::v1::rest::users::calendars::list::{
        MsgraphCalendarListParams, msgraph_calendar_list,
    };

    let body = r##"{ "value": [
        { "id": "CAL1", "name": "Calendar", "isDefaultCalendar": true, "hexColor": "#ff0000" }
    ] }"##;
    let params = MsgraphCalendarListParams::default();
    let coroutine = msgraph_calendar_list(IO, auth(), "me", &params);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/calendars"),
        "got: {request}"
    );
    assert_eq!(out.value[0].id, "CAL1");
    assert_eq!(out.value[0].name.as_deref(), Some("Calendar"));
    assert_eq!(out.value[0].is_default_calendar, Some(true));
}

#[test]
fn event_get_parses_a_series_master() {
    use io_msgraph::v1::rest::users::events::{
        MsgraphDayOfWeek, MsgraphEventType, MsgraphRecurrencePatternType,
        MsgraphRecurrenceRangeType, get::msgraph_event_get,
    };

    let body = r#"{
        "id": "EV1",
        "iCalUId": "040000008200E00074C5B7101A82E008",
        "changeKey": "ck1",
        "type": "seriesMaster",
        "subject": "Stand-up",
        "isAllDay": false,
        "start": { "dateTime": "2026-08-14T09:00:00.0000000", "timeZone": "Romance Standard Time" },
        "end": { "dateTime": "2026-08-14T09:15:00.0000000", "timeZone": "Romance Standard Time" },
        "recurrence": {
            "pattern": { "type": "weekly", "interval": 1, "daysOfWeek": ["monday", "friday"], "firstDayOfWeek": "monday" },
            "range": { "type": "numbered", "startDate": "2026-08-14", "numberOfOccurrences": 10, "recurrenceTimeZone": "Romance Standard Time" }
        },
        "attendees": [
            { "type": "required", "status": { "response": "accepted" }, "emailAddress": { "name": "Bob", "address": "bob@x.org" } }
        ]
    }"#;
    let coroutine = msgraph_event_get(IO, auth(), "me", "EV1", None, Some("x"));
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let event = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/events/EV1?%24expand=x"),
        "got: {request}"
    );
    assert_eq!(event.event_type, Some(MsgraphEventType::SeriesMaster));
    assert_eq!(
        event.ical_uid.as_deref(),
        Some("040000008200E00074C5B7101A82E008")
    );
    let start = event.start.as_option().unwrap();
    assert_eq!(start.time_zone.as_deref(), Some("Romance Standard Time"));
    let recurrence = event.recurrence.as_option().unwrap();
    assert_eq!(
        recurrence.pattern.pattern_type,
        Some(MsgraphRecurrencePatternType::Weekly)
    );
    assert_eq!(
        recurrence.pattern.days_of_week,
        [MsgraphDayOfWeek::Monday, MsgraphDayOfWeek::Friday]
    );
    assert_eq!(
        recurrence.range.range_type,
        Some(MsgraphRecurrenceRangeType::Numbered)
    );
    assert_eq!(recurrence.range.number_of_occurrences, Some(10));
    assert_eq!(event.attendees.as_deref().unwrap().len(), 1);
}

#[test]
fn event_create_posts_into_the_named_calendar() {
    use io_msgraph::v1::rest::users::events::{MsgraphEvent, create::msgraph_event_create};

    let event = MsgraphEvent {
        subject: MsgraphField::Set("Lunch".into()),
        ..Default::default()
    };
    let coroutine = msgraph_event_create(IO, auth(), "me", Some("CAL1"), &event);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 201 Created", r#"{ "id": "EV2" }"#),
    );
    assert_eq!(result.unwrap().response.id, "EV2");

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("POST /v1.0/me/calendars/CAL1/events"),
        "got: {request}"
    );
    assert!(
        request.ends_with(r#"{"subject":"Lunch"}"#),
        "got: {request}"
    );
}

#[test]
fn event_update_patches_only_what_is_set_or_cleared() {
    use io_msgraph::v1::rest::users::events::{MsgraphEvent, update::msgraph_event_update};

    let event = MsgraphEvent {
        subject: MsgraphField::Set("Lunch".into()),
        location: MsgraphField::Null,
        ..Default::default()
    };
    let coroutine = msgraph_event_update(IO, auth(), "me", "EV2", &event);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "id": "EV2" }"#),
    );
    assert!(result.is_ok());

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("PATCH /v1.0/me/events/EV2"),
        "got: {request}"
    );
    assert!(
        request.ends_with(r#"{"subject":"Lunch","location":null}"#),
        "got: {request}"
    );
}

/// A series with an EXDATE and an override, written as a caller writes
/// it: the master created, then each instance the projection names found
/// in its window and deleted or patched.
#[cfg(feature = "ical")]
#[test]
fn a_series_reaches_its_instances_through_the_coroutines() {
    use io_msgraph::v1::rest::users::events::{
        create::msgraph_event_create,
        delete::msgraph_event_delete,
        ical::{MSGRAPH_EVENT_ICAL_SELECT, MsgraphEventInstanceAction, MsgraphEventSeries},
        instances::msgraph_event_instance_list,
        list::MsgraphEventListParams,
        update::msgraph_event_update,
    };

    let document = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\n\
        UID:series@x.org\r\nDTSTART;TZID=Europe/Paris:20261123T140000\r\n\
        DTEND;TZID=Europe/Paris:20261123T150000\r\nRRULE:FREQ=DAILY;COUNT=4\r\n\
        EXDATE;TZID=Europe/Paris:20261125T140000\r\nSUMMARY:Review\r\n\
        END:VEVENT\r\nBEGIN:VEVENT\r\nUID:series@x.org\r\n\
        RECURRENCE-ID;TZID=Europe/Paris:20261124T140000\r\n\
        DTSTART;TZID=Europe/Paris:20261124T160000\r\n\
        DTEND;TZID=Europe/Paris:20261124T170000\r\nSUMMARY:Review\r\n\
        END:VEVENT\r\nEND:VCALENDAR\r\n";
    let series = MsgraphEventSeries::create_from_ical(document.as_bytes()).unwrap();

    let coroutine = msgraph_event_create(IO, auth(), "me", Some("CAL1"), &series.master);
    let created = json_response("HTTP/1.1 201 Created", r#"{ "id": "SM1" }"#);
    let master = run(coroutine, &created).0.unwrap().response;

    let listing = json_response(
        "HTTP/1.1 200 OK",
        r#"{ "value": [
            { "id": "I1", "type": "occurrence", "originalStart": "2026-11-23T13:00:00Z" },
            { "id": "I2", "type": "occurrence", "originalStart": "2026-11-24T13:00:00Z" },
            { "id": "I3", "type": "occurrence", "originalStart": "2026-11-25T13:00:00Z" },
            { "id": "I4", "type": "occurrence", "originalStart": "2026-11-26T13:00:00Z" }
        ] }"#,
    );
    let params = MsgraphEventListParams {
        select: Some(MSGRAPH_EVENT_ICAL_SELECT),
        ..Default::default()
    };

    let mut requests = Vec::new();
    for change in &series.instances {
        let (start, end) = &change.window;
        let coroutine =
            msgraph_event_instance_list(IO, auth(), "me", &master.id, start, end, &params);
        let instances = run(coroutine, &listing).0.unwrap().response.value;
        let instance = instances
            .iter()
            .find(|instance| change.is_instance(instance))
            .unwrap_or_else(|| panic!("no instance for {change:?}"));

        let written = match &change.action {
            MsgraphEventInstanceAction::Delete => {
                let coroutine = msgraph_event_delete(IO, auth(), "me", &instance.id);
                run(coroutine, &empty_response("HTTP/1.1 204 No Content")).1
            }
            MsgraphEventInstanceAction::Update(patch) => {
                let coroutine = msgraph_event_update(IO, auth(), "me", &instance.id, patch);
                let updated = json_response("HTTP/1.1 200 OK", r#"{ "id": "I2" }"#);
                run(coroutine, &updated).1
            }
        };
        requests.push(String::from_utf8_lossy(&written).into_owned());
    }

    let [patch, delete] = requests.as_slice() else {
        panic!("one patch and one delete: {requests:?}");
    };
    assert!(
        patch.starts_with("PATCH /v1.0/me/events/I2"),
        "got: {patch}"
    );
    assert!(
        patch.ends_with(
            r#"{"start":{"dateTime":"2026-11-24T16:00:00","timeZone":"Europe/Paris"},"end":{"dateTime":"2026-11-24T17:00:00","timeZone":"Europe/Paris"}}"#
        ),
        "got: {patch}"
    );
    assert!(
        delete.starts_with("DELETE /v1.0/me/events/I3"),
        "got: {delete}"
    );
}

#[test]
fn event_instance_list_and_calendar_view_carry_their_window() {
    use io_msgraph::v1::rest::users::events::{
        calendar_view::msgraph_calendar_view, instances::msgraph_event_instance_list,
        list::MsgraphEventListParams,
    };

    let params = MsgraphEventListParams::default();
    let empty = json_response("HTTP/1.1 200 OK", r#"{ "value": [] }"#);

    let coroutine = msgraph_event_instance_list(
        IO,
        auth(),
        "me",
        "EV1",
        "2026-01-01T00:00:00Z",
        "2027-01-01T00:00:00Z",
        &params,
    );
    let (result, written) = run(coroutine, &empty);
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/events/EV1/instances?"),
        "got: {request}"
    );
    assert!(
        request.contains("startDateTime=2026-01-01T00%3A00%3A00Z"),
        "got: {request}"
    );
    assert!(
        request.contains("endDateTime=2027-01-01T00%3A00%3A00Z"),
        "got: {request}"
    );

    let coroutine = msgraph_calendar_view(
        IO,
        auth(),
        "me",
        Some("CAL1"),
        "2026-01-01T00:00:00Z",
        "2027-01-01T00:00:00Z",
        &params,
    );
    let (result, written) = run(coroutine, &empty);
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/calendars/CAL1/calendarView?"),
        "got: {request}"
    );
}

#[test]
fn event_delta_parses_changes_and_removals() {
    use io_msgraph::v1::rest::users::events::delta::msgraph_event_delta;

    let body = r#"{
        "value": [
            { "id": "EV1", "seriesMasterId": "SM1", "type": "exception", "changeKey": "ck2" },
            { "id": "EV3", "@removed": { "reason": "deleted" } }
        ],
        "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/calendarView/delta?$deltatoken=abc"
    }"#;
    let coroutine = msgraph_event_delta(
        IO,
        auth(),
        "me",
        None,
        "2026-01-01T00:00:00Z",
        "2027-01-01T00:00:00Z",
        None,
    );
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/calendarView/delta?"),
        "got: {request}"
    );
    assert_eq!(out.value[0].event.series_master_id.as_deref(), Some("SM1"));
    assert!(out.value[0].removed.is_none());
    assert_eq!(out.value[1].removed.as_ref().unwrap().reason, "deleted");
    assert!(out.delta_link.unwrap().contains("deltatoken=abc"));
}

#[test]
fn todo_list_list_reads_the_built_in_lists() {
    use io_msgraph::v1::rest::users::todo::lists::{
        MsgraphTodoWellknownListName,
        list::{MsgraphTodoListListParams, msgraph_todo_list_list},
    };

    let body = r#"{
        "value": [
            { "@odata.etag": "W/\"vpgg2g==\"", "displayName": "Tasks", "isOwner": true,
              "isShared": false, "wellknownListName": "defaultList", "id": "TL1" },
            { "displayName": "Later", "wellknownListName": "somethingNew", "id": "TL2" }
        ]
    }"#;
    let params = MsgraphTodoListListParams::default();
    let coroutine = msgraph_todo_list_list(IO, auth(), "alice@example.com", &params);
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/users/alice@example.com/todo/lists?"),
        "got: {request}"
    );
    assert_eq!(out.value[0].etag.as_deref(), Some("W/\"vpgg2g==\""));
    assert_eq!(
        out.value[0].wellknown_list_name,
        Some(MsgraphTodoWellknownListName::DefaultList)
    );
    assert_eq!(
        out.value[1].wellknown_list_name,
        Some(MsgraphTodoWellknownListName::UnknownFutureValue)
    );
}

#[test]
fn todo_task_get_expands_into_its_list() {
    use io_msgraph::v1::rest::users::todo::tasks::get::msgraph_todo_task_get;

    let body = r#"{
        "id": "TK1",
        "title": "Call",
        "checklistItems": [{ "displayName": "Dial", "isChecked": false, "id": "CI1" }],
        "linkedResources": [{ "webUrl": "mid:abc@example.com", "id": "LR1" }]
    }"#;
    let coroutine =
        msgraph_todo_task_get(IO, auth(), "me", "TL1", "TK1", None, Some("checklistItems"));
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/todo/lists/TL1/tasks/TK1?%24expand=checklistItems "),
        "got: {request}"
    );
    assert_eq!(out.checklist_items[0].display_name.as_deref(), Some("Dial"));
    assert_eq!(
        out.linked_resources[0].web_url.as_deref(),
        Some("mid:abc@example.com")
    );
}

/// A read task written back carries its etag; the edit clears the due
/// date.
#[test]
fn todo_task_writes_post_and_patch_into_the_list() {
    use io_msgraph::v1::rest::users::todo::tasks::{
        MsgraphTodoTask, create::msgraph_todo_task_create, update::msgraph_todo_task_update,
    };

    let read: MsgraphTodoTask = serde_json::from_str(
        r#"{ "@odata.etag": "W/\"e1\"", "id": "TK1", "title": "Call", "hasAttachments": false }"#,
    )
    .unwrap();
    let task = MsgraphTodoTask {
        title: MsgraphField::Set("Call".into()),
        ..Default::default()
    };

    let coroutine = msgraph_todo_task_create(IO, auth(), "me", "TL1", &task);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 201 Created", r#"{ "id": "TK1" }"#),
    );
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("POST /v1.0/me/todo/lists/TL1/tasks "),
        "got: {request}"
    );
    assert!(request.ends_with(r#"{"title":"Call"}"#), "got: {request}");

    let task = MsgraphTodoTask {
        etag: None,
        due_date_time: MsgraphField::Null,
        ..read
    };
    let coroutine = msgraph_todo_task_update(IO, auth(), "me", "TL1", "TK1", &task);
    let (result, written) = run(
        coroutine,
        &json_response("HTTP/1.1 200 OK", r#"{ "id": "TK1" }"#),
    );
    assert!(result.is_ok());
    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("PATCH /v1.0/me/todo/lists/TL1/tasks/TK1 "),
        "got: {request}"
    );
    assert!(
        request
            .ends_with(r#"{"id":"TK1","title":"Call","dueDateTime":null,"hasAttachments":false}"#),
        "got: {request}"
    );
}

/// The first row is a removal as Graph sends it, with two defaulted
/// fields.
#[test]
fn todo_task_delta_parses_changes_and_removals() {
    use io_msgraph::v1::rest::users::todo::tasks::{
        MsgraphTodoTaskStatus, delta::msgraph_todo_task_delta,
    };

    let body = r#"{
        "value": [
            { "isReminderOn": false, "hasAttachments": false, "id": "TK2",
              "@removed": { "reason": "deleted" } },
            { "@odata.etag": "W/\"e2\"", "status": "waitingOnOthers", "title": "Call",
              "id": "TK1", "categories": ["inbox"],
              "linkedResources": [{ "webUrl": "mid:abc@example.com", "id": "LR1" }] }
        ],
        "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/todo/lists/TL1/tasks/delta?$deltatoken=abc"
    }"#;
    let coroutine = msgraph_todo_task_delta(IO, auth(), "me", "TL1", None, Some(50));
    let (result, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", body));
    let out = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/todo/lists/TL1/tasks/delta "),
        "got: {request}"
    );
    assert!(
        request.contains("Prefer: odata.maxpagesize=50"),
        "got: {request}"
    );
    assert_eq!(out.value[0].task.id, "TK2");
    assert_eq!(out.value[0].removed.as_ref().unwrap().reason, "deleted");
    assert!(out.value[1].removed.is_none());
    assert_eq!(out.value[1].task.etag.as_deref(), Some("W/\"e2\""));
    assert_eq!(
        out.value[1].task.status,
        MsgraphField::Set(MsgraphTodoTaskStatus::WaitingOnOthers)
    );
    assert!(out.delta_link.unwrap().contains("deltatoken=abc"));
}

#[test]
fn rejects_an_attachment_over_what_one_request_takes() {
    use io_msgraph::v1::rest::users::messages::attachments::create::msgraph_attachment_create;

    let limit = 3 * 1024 * 1024;
    let content = vec![0; limit + 1];

    let created = json_response("HTTP/1.1 201 Created", r#"{ "id": "AT1" }"#);
    let fits = msgraph_attachment_create(IO, auth(), "me", "ID1", "a.bin", &content[..limit], None);
    assert!(run(fits, &created).0.is_ok());

    let over = refused(msgraph_attachment_create(
        IO,
        auth(),
        "me",
        "ID1",
        "a.bin",
        &content,
        None,
    ));
    assert!(matches!(over, Err(MsgraphSendError::InvalidRequest(_))));
}

#[test]
fn rejects_a_link_off_the_graph_origin() {
    use io_msgraph::v1::rest::users::{
        events::{delta::msgraph_event_delta_from_link, list::msgraph_event_list_from_link},
        todo::{
            lists::{
                delta::msgraph_todo_list_delta_from_link, list::msgraph_todo_list_list_from_link,
            },
            tasks::{
                delta::msgraph_todo_task_delta_from_link, list::msgraph_todo_task_list_from_link,
            },
        },
    };

    for link in [
        "http://graph.microsoft.com/v1.0/me/messages/delta?$deltatoken=abc",
        "https://graph.microsoft.com:8443/v1.0/me/messages/delta?$deltatoken=abc",
        "https://graph.microsoft.com.example.org/v1.0/me/messages/delta",
        "https://other.example/v1.0/me/messages/delta?$deltatoken=abc",
    ] {
        let refusals = [
            refused(msgraph_message_delta_from_link(IO, auth(), link, None)).err(),
            refused(msgraph_contact_delta_from_link(IO, auth(), link, None)).err(),
            refused(msgraph_event_delta_from_link(IO, auth(), link, None)).err(),
            refused(msgraph_event_list_from_link(IO, auth(), link, None)).err(),
            refused(msgraph_todo_list_delta_from_link(IO, auth(), link, None)).err(),
            refused(msgraph_todo_list_list_from_link(IO, auth(), link)).err(),
            refused(msgraph_todo_task_delta_from_link(IO, auth(), link, None)).err(),
            refused(msgraph_todo_task_list_from_link(IO, auth(), link, None)).err(),
        ];

        for err in refusals {
            assert!(
                matches!(err, Some(MsgraphSendError::InvalidRequest(_))),
                "{link}: {err:?}"
            );
        }
    }
}

#[test]
fn a_listing_follows_its_next_link() {
    use io_msgraph::v1::page::msgraph_page_get;

    let first = r#"{
        "value": [{ "id": "AAA", "displayName": "Inbox" }],
        "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/mailFolders?$skip=1"
    }"#;
    let params = Default::default();
    let list = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let (result, _) = run(list, &json_response("HTTP/1.1 200 OK", first));
    let link = result.unwrap().response.next_link.unwrap();

    let last = r#"{ "value": [{ "id": "BBB", "displayName": "Archive" }], "@odata.count": 2 }"#;
    let next = msgraph_page_get::<_, MsgraphMailFolder>(IO, auth(), &link, Some(5));
    let (result, written) = run(next, &json_response("HTTP/1.1 200 OK", last));
    let page = result.unwrap().response;

    let request = String::from_utf8_lossy(&written);
    assert!(
        request.starts_with("GET /v1.0/me/mailFolders?$skip=1 "),
        "got: {request}"
    );
    assert!(request.contains("Authorization: Bearer test-token"));
    assert!(request.contains("Prefer: odata.maxpagesize=5"));
    assert_eq!(page.value[0].id, "BBB");
    assert_eq!(page.next_link, None);
    assert_eq!(page.count, Some(2));

    for link in [
        "http://graph.microsoft.com/v1.0/me/mailFolders?$skip=1",
        "https://other.example/v1.0/me/mailFolders?$skip=1",
    ] {
        let refusal = refused(msgraph_page_get::<_, MsgraphMailFolder>(
            IO,
            auth(),
            link,
            None,
        ));
        assert!(
            matches!(refusal.err(), Some(MsgraphSendError::InvalidRequest(_))),
            "{link}"
        );
    }
}

#[test]
fn a_server_error_is_retryable_only_where_a_repeat_is_safe() {
    let body = r#"{ "error": { "code": "ServiceUnavailable", "message": "Try later." } }"#;
    let unavailable = json_response("HTTP/1.1 503 Service Unavailable", body);

    let send = msgraph_mail_send_mime(IO, auth(), "me", b"Subject: hi\r\n\r\nbody");
    let err = run(send, &unavailable).0.unwrap_err();
    assert!(!err.is_retryable(), "a mail may have left: {err}");

    let params = Default::default();
    let list = msgraph_mail_folder_list(IO, auth(), "me", &params);
    let err = run(list, &unavailable).0.unwrap_err();
    assert!(err.is_retryable(), "{err}");

    let delete = msgraph_mail_folder_delete(IO, auth(), "me", "AAA");
    let err = run(delete, &unavailable).0.unwrap_err();
    assert!(!err.is_retryable(), "a delete may have landed: {err}");

    let throttled = json_response("HTTP/1.1 429 Too Many Requests", body);
    let send = msgraph_mail_send_mime(IO, auth(), "me", b"Subject: hi\r\n\r\nbody");
    let err = run(send, &throttled).0.unwrap_err();
    assert!(
        err.is_retryable(),
        "a throttled request was not taken: {err}"
    );
}

/// A list left alone stays out of the patch, and Graph keeps it.
#[test]
fn a_cleared_recipient_list_reaches_the_patch() {
    let patch = MsgraphMessage {
        to_recipients: MsgraphField::Set(vec![]),
        cc_recipients: MsgraphField::Set(vec![]),
        bcc_recipients: MsgraphField::Set(vec![]),
        reply_to: MsgraphField::Set(vec![]),
        ..Default::default()
    };
    let coroutine = msgraph_message_update(IO, auth(), "me", "ID1", &patch);
    let (_, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", "{}"));

    let request = String::from_utf8_lossy(&written);
    for list in ["toRecipients", "ccRecipients", "bccRecipients", "replyTo"] {
        assert!(
            request.contains(&format!("\"{list}\":[]")),
            "got: {request}"
        );
    }

    let patch = MsgraphMessage {
        is_read: Some(true),
        ..Default::default()
    };
    let coroutine = msgraph_message_update(IO, auth(), "me", "ID1", &patch);
    let (_, written) = run(coroutine, &json_response("HTTP/1.1 200 OK", "{}"));
    assert!(!String::from_utf8_lossy(&written).contains("Recipients"));

    let read: MsgraphMessage = serde_json::from_str(
        r#"{ "toRecipients": [{ "emailAddress": { "address": "a@x.org" } }], "ccRecipients": [] }"#,
    )
    .unwrap();
    assert_eq!(read.to_recipients.as_option().map(Vec::len), Some(1));
    assert_eq!(read.cc_recipients, MsgraphField::Set(vec![]));
    assert!(read.bcc_recipients.is_unset());
}

/// A request the layer refuses before any byte of it was sent (a scheme
/// it does not speak, a method that is no token) is no failure of the
/// exchange: `http_send_error` gives `None` for it, on the send error as
/// on the client error.
#[cfg(feature = "std")]
#[test]
fn http_send_error_is_none_for_a_refusal() {
    use io_msgraph::v1::{
        client::error::MsgraphClientError,
        send::{MsgraphRequest, msgraph_send},
    };
    use url::Url;

    let auth = SecretString::from("Bearer token");
    let ftp = Url::parse("ftp://graph.microsoft.com/v1.0/me").unwrap();
    let https = Url::parse("https://graph.microsoft.com/v1.0/me").unwrap();

    let requests = [
        MsgraphRequest::get(&auth, ftp),
        MsgraphRequest::with_method(&auth, "GE T", https, None, Vec::new()),
    ];

    for request in requests {
        let (sent, _) = run(msgraph_send::<_, serde_json::Value>(IO, request), &[]);
        let err = sent.unwrap_err();
        assert!(err.http_send_error().is_none(), "{err:?}");

        let err = MsgraphClientError::from(err);
        assert!(err.http_send_error().is_none(), "{err:?}");
    }
}

fn request() -> MsgraphRequest {
    let url = Url::parse("https://graph.microsoft.com/v1.0/me").unwrap();
    MsgraphRequest::get(&SecretString::from("Bearer t"), url)
}

#[test]
fn a_path_segment_keeps_a_graph_id_and_encodes_separators() {
    let id = "AAMkAGI2T-_x=";
    assert_eq!(path_segment(id).unwrap(), id);
    assert_eq!(path_segment("A/B?c#d e%").unwrap(), "A%2FB%3Fc%23d%20e%25");
    assert_eq!(path_segment("Envoyés").unwrap(), "Envoy%C3%A9s");
    assert_eq!(
        user_path("a b@example.org").unwrap(),
        "users/a%20b@example.org"
    );
    assert_eq!(user_path("me").unwrap(), "me");
}

#[test]
fn a_path_segment_refuses_what_url_resolution_drops() {
    for raw in ["", ".", "..", ".\t.", "a\nb"] {
        let err = path_segment(raw).unwrap_err();
        assert!(matches!(err, MsgraphSendError::InvalidRequest(_)));

        let err = user_path(raw).unwrap_err();
        assert!(matches!(err, MsgraphSendError::InvalidRequest(_)));
    }
}

/// The URL is built as a listing builds it: no request goes out
/// without its parameters, and the cause is said once.
#[test]
fn a_parameter_the_serializer_refuses_fails_the_call() {
    #[derive(Serialize)]
    struct Nested {
        top: u32,
    }

    #[derive(Serialize)]
    struct Params {
        #[serde(rename = "$top")]
        top: Option<u32>,
        nested: Nested,
    }

    let build = |params: &Params| -> Result<Url, MsgraphSendError> {
        let mut url = Url::parse(MSGRAPH_API_BASE)?.join("me/mailFolders")?;
        url.query_pairs_mut()
            .extend_pairs(http_query_serialize(params)?);

        Ok(url)
    };

    let params = Params {
        top: Some(10),
        nested: Nested { top: 1 },
    };
    let err = build(&params).unwrap_err();
    let cause = HttpQuerySerializeError::UnsupportedShape;

    assert!(
        matches!(err, MsgraphSendError::InvalidRequest(_)),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        format!("Invalid Microsoft Graph request: {cause}")
    );
    assert!(err.source().is_none());
}

#[test]
fn a_request_asks_one_send_with_the_default_bounds() {
    let run = script(msgraph_send::<_, Value>(IO, request()), vec![ok(b"{}")]);
    run.output.as_ref().unwrap();

    let [HttpYield::Send(ask)] = &run.asked[..] else {
        panic!("expected one send");
    };
    assert_eq!(ask.max_body_len, HTTP_DEFAULT_MAX_BODY_LEN);
    assert_eq!(ask.profile, Default::default());
    assert_eq!(ask.request.method, "GET");

    let wire = run.wire();
    assert!(wire.starts_with("GET /v1.0/me HTTP/1.1\r\n"), "{wire}");
    assert!(wire.contains("host: graph.microsoft.com\r\n"), "{wire}");
    assert!(wire.contains("Authorization: Bearer t\r\n"), "{wire}");
    assert!(wire.contains("Accept: application/json\r\n"), "{wire}");
}

#[test]
fn a_redirect_fails_with_its_url_kept_out_of_the_message() {
    let location = "https://alice:hunter2@other.example.com/v1.0/me?token=s3cr3t";
    let reply = send_with(302, &[("Location", location)]);
    let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);

    let err = run.output.unwrap_err();

    for shown in [err.to_string(), format!("{err:?}")] {
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(!shown.contains("s3cr3t"), "{shown}");
        assert!(shown.contains("https://[REDACTED]@other.example.com/v1.0/me?token=[REDACTED]"));
    }

    assert!(matches!(
        err,
        MsgraphSendError::UnexpectedRedirect(url) if url.as_str() == location
    ));
}

#[test]
fn a_redirect_without_a_location_reads_as_an_api_error() {
    let reply = send_with(302, &[]);
    let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);
    assert_eq!(run.output.unwrap_err().status(), Some(302));
}

#[test]
fn a_host_failure_is_a_send_error() {
    let reply = fail(HttpSendError::Net(NetError::Interrupted));
    let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);

    let err = run.output.unwrap_err();
    assert!(matches!(
        err.http_send_error(),
        Some(HttpSendError::Net(NetError::Interrupted))
    ));
}

#[test]
fn a_request_the_host_cannot_serialise_is_invalid() {
    let err = HttpRequestError::InvalidHeaderValue("Authorization".into());
    let reply = fail(HttpSendError::Send(Http11SendError::InvalidRequest(err)));
    let run = script(msgraph_send::<_, Value>(IO, request()), vec![reply]);
    assert!(matches!(
        run.output.unwrap_err(),
        MsgraphSendError::InvalidRequest(_)
    ));
}

#[test]
fn a_raw_body_is_bounded_by_its_caller() {
    let request = MsgraphRequest::get_bytes(&SecretString::from("Bearer t"), request().request.url);
    let run = script(msgraph_send_bytes(IO, request, 7), vec![ok(b"raw")]);
    assert_eq!(run.output.as_ref().unwrap().response, b"raw");

    let [HttpYield::Send(ask)] = &run.asked[..] else {
        panic!("expected one send");
    };
    assert_eq!(ask.max_body_len, 7);
    let accept = ask.request.headers.iter().any(|(name, _)| name == "Accept");
    assert!(!accept);
}
