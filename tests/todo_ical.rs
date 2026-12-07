//! # To Do tasks as iCalendar
//!
//! The projection of To Do tasks onto VTODOs and back.

mod folding;

use io_msgraph::v1::{
    field::MsgraphField,
    rest::users::{
        contacts::MsgraphSingleValueExtendedProperty,
        events::{
            MsgraphDateTimeTimeZone, MsgraphDayOfWeek, MsgraphRecurrencePatternType,
            MsgraphRecurrenceRangeType,
        },
        messages::MsgraphImportance,
        todo::tasks::{MsgraphTodoTask, MsgraphTodoTaskStatus, ical::*},
    },
};
use jiff::{civil::Date, tz::TimeZone};

use crate::folding::{folded, sample, unfolded};

const PARIS: &str = "Europe/Paris";

/// A task as Graph answers it, every date in UTC.
fn graph_task() -> MsgraphTodoTask {
    serde_json::from_str(
        r#"{
            "@odata.etag": "W/\"vpggFQef0kKogJ7hQ62IOgAAFiCgrQ==\"",
            "importance": "high",
            "isReminderOn": true,
            "status": "waitingOnOthers",
            "title": "Call the plumber",
            "createdDateTime": "2026-11-06T07:48:08.8504724Z",
            "lastModifiedDateTime": "2026-11-06T07:48:09.3102687Z",
            "hasAttachments": false,
            "categories": ["inbox", "@phone"],
            "id": "AAMkTASK=",
            "body": {"content": "line one\nline two", "contentType": "text"},
            "dueDateTime": {"dateTime": "2026-11-19T23:00:00.0000000", "timeZone": "UTC"},
            "startDateTime": {"dateTime": "2026-11-17T23:00:00.0000000", "timeZone": "UTC"},
            "reminderDateTime": {"dateTime": "2026-11-20T08:00:00.0000000", "timeZone": "UTC"},
            "linkedResources": [{
                "webUrl": "https://outlook.office365.com/owa/?ItemID=AAMk",
                "applicationName": "Outlook",
                "displayName": "Leak in the kitchen",
                "id": "ba124565-3cff-4dce-96c6-544a92e4579b"
            }],
            "singleValueExtendedProperties": [{
                "id": "String {c8e5e5cf-3f6c-4f0a-9d4e-52f1e7b2a9d3} Name pimalaya-ical",
                "value": "UID:task-1\nCONTACT:Bob"
            }]
        }"#,
    )
    .unwrap()
}

/// The VTODO lines of a document, stamps aside, in order.
fn lines(ical: &str) -> Vec<&str> {
    let start = ical.find("BEGIN:VTODO").unwrap();
    let end = ical.find("END:VTODO").unwrap();
    ical[start..end]
        .split("\r\n")
        .filter(|line| !line.is_empty())
        .filter(|line| {
            !["DTSTAMP", "CREATED", "LAST-MODIFIED"]
                .iter()
                .any(|n| line.starts_with(n))
        })
        .collect()
}

/// The task Graph keeps from a create body: dates truncated to the
/// midnight of the zone they were sent in, answered in UTC, and the
/// stash returned only through the expand.
fn stored(mut task: MsgraphTodoTask) -> MsgraphTodoTask {
    for field in [
        &mut task.due_date_time,
        &mut task.start_date_time,
        &mut task.completed_date_time,
    ] {
        if let MsgraphField::Set(value) = field {
            let date = value.date_time.get(..10).unwrap().parse::<Date>().unwrap();
            let tz = TimeZone::get(value.time_zone.as_deref().unwrap()).unwrap();
            let utc = date
                .at(0, 0, 0, 0)
                .to_zoned_datetime(tz)
                .unwrap()
                .timestamp();
            *value = MsgraphDateTimeTimeZone {
                date_time: utc.strftime("%Y-%m-%dT%H:%M:%S.0000000").to_string(),
                time_zone: Some("UTC".into()),
            };
        }
    }
    task.id = "AAMkTASK=".into();
    task.last_modified_date_time = Some("2026-11-06T08:00:00Z".into());
    task
}

#[test]
fn a_graph_task_reads_as_one_vtodo() {
    let ical = graph_task().to_ical(PARIS);

    assert_eq!(
        lines(&ical),
        [
            "BEGIN:VTODO",
            "UID:task-1",
            "SUMMARY:Call the plumber",
            "DESCRIPTION:line one\\nline two",
            "DTSTART;VALUE=DATE:20261118",
            "DUE;VALUE=DATE:20261120",
            "PRIORITY:1",
            "X-MSGRAPH-STATUS:waitingOnOthers",
            "CATEGORIES:inbox,@phone",
            "ATTACH;X-MSGRAPH-LINKED-RESOURCE=\"ba124565-3cff-4dce-96c6-544a92e4579b\":https://outlook.office365.com/owa/?ItemID=AAMk",
            "CONTACT:Bob",
            "BEGIN:VALARM",
            "ACTION:DISPLAY",
            "TRIGGER;VALUE=DATE-TIME:20261120T080000Z",
            "DESCRIPTION:Reminder",
            "END:VALARM",
        ]
    );
}

#[test]
fn a_due_date_is_the_nearest_midnight_in_the_callers_zone() {
    let mut task = MsgraphTodoTask::default();

    // NOTE: To Do keeps the midnight of the zone that wrote the date.
    for (stored, zone, date) in [
        ("2026-11-20T00:00:00.0000000", "UTC", "20261120"),
        ("2026-11-20T00:00:00.0000000", "Europe/Paris", "20261120"),
        ("2026-11-19T23:00:00.0000000", "Europe/Paris", "20261120"),
        (
            "2026-11-20T05:00:00.0000000",
            "America/New_York",
            "20261120",
        ),
        (
            "2026-11-20T00:00:00.0000000",
            "Pacific Standard Time",
            "20261120",
        ),
    ] {
        task.due_date_time = MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: stored.into(),
            time_zone: Some("UTC".into()),
        });
        let expected = format!("DUE;VALUE=DATE:{date}");
        assert!(
            lines(&task.to_ical(zone)).contains(&expected.as_str()),
            "{zone}"
        );
    }
}

#[test]
fn a_written_task_reads_back_as_written() {
    let written = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Pimalaya//android//EN\r\n\
        BEGIN:VTODO\r\nUID:task-2\r\nDTSTAMP:20261106T080000Z\r\n\
        SUMMARY:Answer Léa\r\nDUE;VALUE=DATE:20261030\r\nPRIORITY:5\r\n\
        STATUS:NEEDS-ACTION\r\nCATEGORIES:Work,calls\r\n\
        CONTACT;ALTREP=\"mailto:lea@example.net\":Léa Martin\r\n\
        RELATED-TO;RELTYPE=PARENT:project-1\r\nATTACH:mid:abc%2F1@example.net\r\n\
        X-APP-ORDER:3\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    let body = MsgraphTodoTask::create_from_ical(written.as_bytes(), PARIS).unwrap();
    assert_eq!(
        body.importance,
        MsgraphField::Set(MsgraphImportance::Normal)
    );
    assert_eq!(
        body.status,
        MsgraphField::Set(MsgraphTodoTaskStatus::NotStarted)
    );
    assert_eq!(
        body.categories,
        MsgraphField::Set(vec!["Work".into(), "calls".into()])
    );
    assert_eq!(
        body.due_date_time,
        MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-10-30T00:00:00".into(),
            time_zone: Some(PARIS.into()),
        })
    );

    let read = stored(body).to_ical(PARIS);
    let mut expected = lines(written);
    let mut read = lines(&read);
    expected.sort_unstable();
    read.sort_unstable();
    assert_eq!(read, expected);
}

#[test]
fn coarse_lines_come_back_while_graph_agrees() {
    let written = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:task-3\r\n\
        DUE;TZID=Europe/Paris:20261120T143000\r\nCOMPLETED:20261105T231500Z\r\n\
        STATUS:CANCELLED\r\nPRIORITY:3\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    let body = MsgraphTodoTask::create_from_ical(written.as_bytes(), PARIS).unwrap();
    assert_eq!(
        body.status,
        MsgraphField::Set(MsgraphTodoTaskStatus::Completed)
    );
    assert_eq!(body.importance, MsgraphField::Set(MsgraphImportance::High));
    assert_eq!(
        body.completed_date_time,
        MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-11-06T00:15:00".into(),
            time_zone: Some(PARIS.into()),
        })
    );

    let task = stored(body);
    let read = task.to_ical(PARIS);
    for line in [
        "DUE;TZID=Europe/Paris:20261120T143000",
        "COMPLETED:20261105T231500Z",
        "STATUS:CANCELLED",
        "PRIORITY:3",
    ] {
        assert!(lines(&read).contains(&line), "{line}");
    }
    assert!(read.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\n"));

    let mut edited = task;
    edited.importance = MsgraphField::Set(MsgraphImportance::Low);
    edited.status = MsgraphField::Set(MsgraphTodoTaskStatus::InProgress);
    edited.due_date_time = MsgraphField::Set(MsgraphDateTimeTimeZone {
        date_time: "2026-11-21T23:00:00.0000000".into(),
        time_zone: Some("UTC".into()),
    });
    let read = edited.to_ical(PARIS);
    let read = lines(&read);
    for line in ["DUE;VALUE=DATE:20261122", "STATUS:IN-PROCESS", "PRIORITY:9"] {
        assert!(read.contains(&line), "{line}");
    }
    assert!(
        !read
            .iter()
            .any(|line| line.contains("CANCELLED") || *line == "PRIORITY:3")
    );
}

#[test]
fn graph_only_states_ride_their_own_property() {
    let open = |doc: &str| {
        let doc = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:4\r\n{doc}END:VTODO\r\nEND:VCALENDAR\r\n"
        );
        MsgraphTodoTask::from_ical(doc.as_bytes(), PARIS)
            .unwrap()
            .status
    };

    assert_eq!(
        open("X-MSGRAPH-STATUS:waitingOnOthers\r\n"),
        MsgraphField::Set(MsgraphTodoTaskStatus::WaitingOnOthers)
    );
    assert_eq!(
        open("STATUS:NEEDS-ACTION\r\nX-MSGRAPH-STATUS:deferred\r\n"),
        MsgraphField::Set(MsgraphTodoTaskStatus::Deferred)
    );
    assert_eq!(
        open("STATUS:COMPLETED\r\nX-MSGRAPH-STATUS:deferred\r\n"),
        MsgraphField::Set(MsgraphTodoTaskStatus::Completed)
    );

    let mut task = graph_task();
    task.status = MsgraphField::Set(MsgraphTodoTaskStatus::Deferred);
    let read = task.to_ical(PARIS);
    assert!(lines(&read).contains(&"X-MSGRAPH-STATUS:deferred"));
    assert!(!read.contains("\r\nSTATUS:"));
}

#[test]
fn an_update_sends_what_changed() {
    let base = graph_task().to_ical(PARIS);
    let edited = base.replace("SUMMARY:Call the plumber", "SUMMARY:Call the plumber again");

    let update =
        MsgraphTodoTask::update_from_ical(edited.as_bytes(), base.as_bytes(), PARIS).unwrap();

    assert_eq!(
        serde_json::to_value(&update).unwrap(),
        serde_json::json!({"title": "Call the plumber again"})
    );
}

#[test]
fn a_recurrence_repeats_on_the_due_date() {
    let doc = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:5\r\nDUE;VALUE=DATE:20261109\r\n\
        RRULE:FREQ=WEEKLY;INTERVAL=2;COUNT=3\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    let task = MsgraphTodoTask::from_ical(doc.as_bytes(), PARIS).unwrap();
    let recurrence = task.recurrence.as_option().unwrap();
    assert_eq!(
        recurrence.pattern.pattern_type,
        Some(MsgraphRecurrencePatternType::Weekly)
    );
    assert_eq!(recurrence.pattern.days_of_week, [MsgraphDayOfWeek::Monday]);
    assert_eq!(
        recurrence.range.range_type,
        Some(MsgraphRecurrenceRangeType::Numbered)
    );
    assert_eq!(recurrence.range.start_date.as_deref(), Some("2026-11-09"));
    assert_eq!(
        recurrence.pattern.first_day_of_week,
        Some(MsgraphDayOfWeek::Monday)
    );

    // NOTE: how Graph answers that recurrence, padded.
    let graph = |first_day: &str| -> MsgraphTodoTask {
        let json = r#"{
            "id": "AAMkREC=",
            "dueDateTime": {"dateTime": "2026-11-09T00:00:00.0000000", "timeZone": "Europe/Paris"},
            "recurrence": {
                "pattern": {"type": "weekly", "interval": 2, "month": 0, "dayOfMonth": 0,
                    "daysOfWeek": ["monday"], "firstDayOfWeek": "FIRST", "index": "first"},
                "range": {"type": "numbered", "startDate": "2026-11-09", "endDate": "2026-12-07",
                    "recurrenceTimeZone": "Europe/Paris", "numberOfOccurrences": 3}
            }
        }"#;
        serde_json::from_str(&json.replace("FIRST", first_day)).unwrap()
    };

    let read = MsgraphTodoTask {
        single_value_extended_properties: task.single_value_extended_properties.clone(),
        ..graph("monday")
    }
    .to_ical(PARIS);
    assert!(lines(&read).contains(&"RRULE:FREQ=WEEKLY;INTERVAL=2;COUNT=3"));

    let read = MsgraphTodoTask {
        single_value_extended_properties: task.single_value_extended_properties,
        ..graph("sunday")
    }
    .to_ical(PARIS);
    assert!(lines(&read).contains(&"RRULE:FREQ=WEEKLY;BYDAY=MO;INTERVAL=2;WKST=SU;COUNT=3"));
}

#[test]
fn an_absolute_alarm_is_the_reminder_and_others_survive_whole() {
    let doc = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:7\r\n\
        BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER;RELATED=END:-PT15M\r\nDESCRIPTION:Soon\r\nEND:VALARM\r\n\
        BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER;VALUE=DATE-TIME:20261120T080000Z\r\nDESCRIPTION:Now\r\nEND:VALARM\r\n\
        END:VTODO\r\nEND:VCALENDAR\r\n";

    let task = MsgraphTodoTask::from_ical(doc.as_bytes(), PARIS).unwrap();
    assert_eq!(task.is_reminder_on, MsgraphField::Set(true));
    assert_eq!(
        task.reminder_date_time,
        MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-11-20T08:00:00".into(),
            time_zone: Some("UTC".into()),
        })
    );

    let read = stored(task).to_ical(PARIS);
    assert!(read.contains(
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER;RELATED=END:-PT15M\r\nDESCRIPTION:Soon\r\nEND:VALARM\r\n"
    ));
    assert!(read.contains("TRIGGER;VALUE=DATE-TIME:20261120T080000Z\r\n"));
}

/// A document whose VTODO holds `extra`, its lines ended by `eol`.
fn stashing(extra: &str, eol: &str) -> String {
    [
        "BEGIN:VCALENDAR",
        "BEGIN:VTODO",
        extra,
        "END:VTODO",
        "END:VCALENDAR",
        "",
    ]
    .join(eol)
}

#[test]
fn a_folded_uid_and_a_folded_written_form_read_back_whole() {
    let uid = "040000008200E00074C5B7101A82".repeat(4);
    let lines = [
        format!("UID:{uid}"),
        String::from("DUE;TZID=Europe/Paris;X-NOTE=\"the end of the working day\":20261120T170000"),
    ];
    let extra = lines.each_ref().map(|line| folded(line, 75, "\r\n"));
    let doc = stashing(&extra.join("\r\n"), "\r\n");

    let task = MsgraphTodoTask::from_ical(doc.as_bytes(), PARIS).unwrap();
    assert_eq!(task.stashed_uid().as_deref(), Some(uid.as_str()));

    let back = unfolded(&stored(task).to_ical(PARIS));
    for line in &lines {
        assert!(back.contains(line), "{back:?}");
    }
}

#[test]
fn a_stash_stored_folded_reads_back_whole() {
    let lines = [
        format!("UID:{}", "040000008200E00074C5B7101A82".repeat(4)),
        format!("X-CUSTOM:{}", sample(200)),
        String::from("CONTACT:Bob"),
    ];
    // NOTE: the stash once held each line as its writer folded it.
    let value = lines.each_ref().map(|line| folded(line, 75, "\r\n"));
    let task = MsgraphTodoTask {
        single_value_extended_properties: MsgraphField::Set(vec![
            MsgraphSingleValueExtendedProperty {
                id: MSGRAPH_TODO_TASK_STASH_ID.into(),
                value: value.join("\n"),
            },
        ]),
        ..graph_task()
    };

    assert_eq!(task.stashed_uid().as_deref(), Some(&lines[0][4..]));

    let back = unfolded(&task.to_ical(PARIS));
    for line in &lines {
        assert!(back.contains(line), "{back:?}");
    }
}

#[test]
fn a_weekday_that_is_not_ascii_is_refused() {
    for day in ["\u{e9}", "\u{e9}a", "\u{20ac}", "1\u{20ac}", "M\u{e9}"] {
        let rule = format!("FREQ=WEEKLY;BYDAY={day}");
        let extra = format!("DUE;VALUE=DATE:20261109\r\nRRULE:{rule}");
        let doc = stashing(&extra, "\r\n");

        assert!(matches!(
            MsgraphTodoTask::from_ical(doc.as_bytes(), PARIS),
            Err(MsgraphTodoTaskIcalError::UnsupportedRecurrence(refused)) if refused == rule
        ));

        // NOTE: a rule a stash holds is read against Graph's too.
        let mut task = graph_task();
        task.single_value_extended_properties =
            MsgraphField::Set(vec![MsgraphSingleValueExtendedProperty {
                id: MSGRAPH_TODO_TASK_STASH_ID.into(),
                value: format!("RRULE:{rule}"),
            }]);
        assert!(!task.to_ical(PARIS).contains("RRULE"));
    }
}

#[test]
fn a_document_without_a_task_is_refused() {
    let event = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:8\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let empty = "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n";
    let rule = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:9\r\nDUE;VALUE=DATE:20261109\r\n\
        RRULE:FREQ=HOURLY\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    assert!(matches!(
        MsgraphTodoTask::from_ical(event.as_bytes(), PARIS),
        Err(MsgraphTodoTaskIcalError::NotATodo(name)) if name == "VEVENT"
    ));
    assert!(matches!(
        MsgraphTodoTask::from_ical(empty.as_bytes(), PARIS),
        Err(MsgraphTodoTaskIcalError::NoTodo)
    ));
    assert!(matches!(
        MsgraphTodoTask::from_ical(rule.as_bytes(), PARIS),
        Err(MsgraphTodoTaskIcalError::UnsupportedRecurrence(rule)) if rule == "FREQ=HOURLY"
    ));
}
