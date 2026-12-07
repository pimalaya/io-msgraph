//! # Resources
//!
//! The JSON shapes of the Graph resources: what a PATCH body leaves out,
//! clears or sets, and what a read keeps.

use io_msgraph::v1::{
    field::MsgraphField,
    page::MsgraphPage,
    rest::users::{
        calendars::MsgraphCalendar,
        events::{MsgraphEvent, MsgraphOnlineMeetingProviderType},
        messages::{MsgraphMessage, list::MsgraphMessageListResponse},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A calendar of a tenant with Teams, as Graph answers it.
const TEAMS_CALENDAR: &str = r#"{
    "id": "AAMkADczZWY5NjZhAAA=",
    "name": "Calendar",
    "isDefaultCalendar": true,
    "canEdit": true,
    "allowedOnlineMeetingProviders": ["teamsForBusiness"],
    "defaultOnlineMeetingProvider": "teamsForBusiness"
}"#;

/// A calendar of the test tenant, which allows no provider.
const PLAIN_CALENDAR: &str = r#"{
    "id": "AAMkADczZWY5NjZhAAA=",
    "name": "Calendar",
    "isDefaultCalendar": true,
    "canEdit": true,
    "allowedOnlineMeetingProviders": [],
    "defaultOnlineMeetingProvider": "unknown"
}"#;

/// A Teams meeting as Graph answers it.
const TEAMS_EVENT: &str = r#"{
    "@odata.etag": "W/\"vpggFQef0kKogJ7hQ62IOgAABrBCFA==\"",
    "id": "AAMkADczZWY5NjZhAAA=",
    "subject": "Review",
    "isOnlineMeeting": true,
    "onlineMeetingProvider": "teamsForBusiness",
    "onlineMeeting": {"joinUrl": "https://teams.microsoft.com/l/meetup-join/19%3ameeting"}
}"#;

/// An event of the test tenant, which allows no provider.
const PLAIN_EVENT: &str = r#"{
    "@odata.etag": "W/\"vpggFQef0kKogJ7hQ62IOgAABrBCFA==\"",
    "id": "AAMkADczZWY5NjZhAAA=",
    "subject": "Hackathon",
    "isOnlineMeeting": false,
    "onlineMeetingProvider": "unknown",
    "onlineMeeting": null
}"#;

#[derive(Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
struct Body {
    #[serde(default, skip_serializing_if = "MsgraphField::is_unset")]
    name: MsgraphField<String>,
    #[serde(default, skip_serializing_if = "MsgraphField::is_unset")]
    phones: MsgraphField<Vec<String>>,
}

#[test]
fn unset_fields_are_omitted() {
    let body = serde_json::to_value(Body::default()).unwrap();
    assert_eq!(body, json!({}));
}

#[test]
fn null_fields_serialize_as_explicit_null() {
    let body = Body {
        name: MsgraphField::Null,
        phones: MsgraphField::Null,
    };
    assert_eq!(
        serde_json::to_value(&body).unwrap(),
        json!({ "name": null, "phones": null })
    );
}

#[test]
fn set_fields_serialize_as_values_including_empty_collections() {
    let body = Body {
        name: MsgraphField::Set(String::from("Jane")),
        phones: MsgraphField::Set(vec![]),
    };
    assert_eq!(
        serde_json::to_value(&body).unwrap(),
        json!({ "name": "Jane", "phones": [] })
    );
}

#[test]
fn deserialization_distinguishes_missing_from_null() {
    let body: Body = serde_json::from_value(json!({ "name": null })).unwrap();
    assert_eq!(body.name, MsgraphField::Null);
    assert_eq!(body.phones, MsgraphField::Unset);

    let body: Body = serde_json::from_value(json!({ "phones": ["+33"] })).unwrap();
    assert_eq!(body.name, MsgraphField::Unset);
    assert_eq!(body.phones, MsgraphField::Set(vec![String::from("+33")]));
}

#[test]
fn a_page_leaves_out_the_links_and_the_count_it_does_not_hold() {
    let page = MsgraphPage::<String> {
        value: [String::from("a")].into(),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_string(&page).unwrap(),
        r#"{"value":["a"],"@odata.nextLink":null}"#
    );

    let read: MsgraphPage<String> =
        serde_json::from_str(r#"{ "@odata.deltaLink": "d", "@odata.count": 3 }"#).unwrap();
    assert!(read.value.is_empty());
    assert_eq!(read.delta_link.as_deref(), Some("d"));
    assert_eq!(read.count, Some(3));
}

#[test]
fn a_calendar_reads_its_online_meeting_providers() {
    let teams: MsgraphCalendar = serde_json::from_str(TEAMS_CALENDAR).unwrap();
    let plain: MsgraphCalendar = serde_json::from_str(PLAIN_CALENDAR).unwrap();
    assert_eq!(
        teams.allowed_online_meeting_providers,
        Some(vec![MsgraphOnlineMeetingProviderType::TeamsForBusiness])
    );
    assert_eq!(
        plain.allowed_online_meeting_providers,
        Some(Vec::new()),
        "none allowed is not none read"
    );
    assert_eq!(
        plain.default_online_meeting_provider,
        Some(MsgraphOnlineMeetingProviderType::Unknown)
    );

    let teams = serde_json::to_value(&teams).unwrap();
    let plain = serde_json::to_value(&plain).unwrap();
    assert_eq!(
        teams["allowedOnlineMeetingProviders"],
        serde_json::json!(["teamsForBusiness"])
    );
    assert_eq!(teams["defaultOnlineMeetingProvider"], "teamsForBusiness");
    assert_eq!(
        plain["allowedOnlineMeetingProviders"],
        serde_json::json!([])
    );
    assert_eq!(plain["defaultOnlineMeetingProvider"], "unknown");
}

#[test]
fn an_update_can_clear_the_categories() {
    let clear = MsgraphMessage {
        categories: MsgraphField::Set(Vec::new()),
        ..Default::default()
    };
    let keep = MsgraphMessage::default();

    assert_eq!(
        serde_json::to_string(&clear).unwrap(),
        r#"{"categories":[]}"#
    );
    assert_eq!(serde_json::to_string(&keep).unwrap(), "{}");
}

#[test]
fn an_event_reads_and_writes_back_its_online_meeting_provider() {
    let teams: MsgraphEvent = serde_json::from_str(TEAMS_EVENT).unwrap();
    let plain: MsgraphEvent = serde_json::from_str(PLAIN_EVENT).unwrap();
    assert_eq!(
        teams.online_meeting_provider,
        MsgraphField::Set(MsgraphOnlineMeetingProviderType::TeamsForBusiness)
    );
    assert_eq!(
        plain.online_meeting_provider,
        MsgraphField::Set(MsgraphOnlineMeetingProviderType::Unknown)
    );

    let teams = serde_json::to_value(&teams).unwrap();
    let plain = serde_json::to_value(&plain).unwrap();
    assert_eq!(teams["onlineMeetingProvider"], "teamsForBusiness");
    assert_eq!(plain["onlineMeetingProvider"], "unknown");
}

#[test]
fn a_provider_this_version_does_not_know_reads_as_unknown() {
    let event = PLAIN_EVENT.replace("\"unknown\"", "\"zoomForBusiness\"");

    let event: MsgraphEvent = serde_json::from_str(&event).unwrap();

    assert_eq!(
        event.online_meeting_provider,
        MsgraphField::Set(MsgraphOnlineMeetingProviderType::Unknown)
    );
}

#[test]
fn an_event_left_without_provider_sends_none() {
    let patch = MsgraphEvent {
        is_online_meeting: MsgraphField::Set(true),
        ..Default::default()
    };

    let body = serde_json::to_string(&patch).unwrap();

    assert_eq!(body, r#"{"isOnlineMeeting":true}"#);
}

#[test]
fn a_counted_page_carries_its_count() {
    let body = r#"{"@odata.count":3,"value":[]}"#;
    let page: MsgraphMessageListResponse = serde_json::from_str(body).unwrap();
    assert_eq!(page.count, Some(3));
}
