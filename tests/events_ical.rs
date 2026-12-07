//! # Events as iCalendar
//!
//! The projection of Graph events onto VEVENTs and back, series and their
//! instances included.

mod folding;

use io_msgraph::v1::{
    field::MsgraphField,
    rest::users::{
        contacts::MsgraphSingleValueExtendedProperty,
        events::{
            MsgraphAttendee, MsgraphAttendeeType, MsgraphDateTimeTimeZone, MsgraphDayOfWeek,
            MsgraphEvent, MsgraphEventType, MsgraphFreeBusyStatus, MsgraphPatternedRecurrence,
            MsgraphRecurrencePattern, MsgraphRecurrencePatternType, MsgraphRecurrenceRange,
            MsgraphRecurrenceRangeType, MsgraphResponseStatus, MsgraphResponseType,
            MsgraphWeekIndex, ical::*,
        },
        messages::{MsgraphBodyType, MsgraphEmailAddress, MsgraphItemBody, MsgraphRecipient},
    },
};
use jiff::{Span, Timestamp, tz::TimeZone};

use crate::folding::{folded, sample, unfolded};

/// A Google invitation as Microsoft 365 filed it, seen live: its global
/// object id wraps the organizer's UID.
const WRAPPED: &str = "040000008200E00074C5B7101A82E00800000000000000000000000000000000000000002D0000007643616C2D556964010000006D6F612D393839663030616435646236393839663030616435646236406D6F6100";

/// The heads of lines the projection does not manage.
const UNMANAGED: [&str; 3] = [
    "X-CUSTOM",
    "COMMENT;LANGUAGE=fr",
    "X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-TITLE=\"Caf\u{e9}, Z\u{fc}rich\"",
];

/// The EXDATE of the 25 November occurrence.
const EXDATE: &str = "EXDATE;TZID=Europe/Paris:20261125T140000\r\n";

/// A weekly series in a Windows-named zone, as Outlook creates one.
fn master() -> MsgraphEvent {
    MsgraphEvent {
        id: "SM1".into(),
        ical_uid: Some("040000008200E0".into()),
        last_modified_date_time: Some("2026-08-01T10:00:00Z".into()),
        subject: MsgraphField::Set("Stand-up".into()),
        start: MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-08-14T09:00:00.0000000".into(),
            time_zone: Some("Romance Standard Time".into()),
        }),
        end: MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-08-14T09:15:00.0000000".into(),
            time_zone: Some("Romance Standard Time".into()),
        }),
        is_all_day: MsgraphField::Set(false),
        recurrence: MsgraphField::Set(MsgraphPatternedRecurrence {
            pattern: MsgraphRecurrencePattern {
                pattern_type: Some(MsgraphRecurrencePatternType::Weekly),
                interval: Some(1),
                days_of_week: vec![MsgraphDayOfWeek::Monday, MsgraphDayOfWeek::Friday],
                first_day_of_week: Some(MsgraphDayOfWeek::Monday),
                ..Default::default()
            },
            range: MsgraphRecurrenceRange {
                range_type: Some(MsgraphRecurrenceRangeType::Numbered),
                start_date: Some("2026-08-14".into()),
                number_of_occurrences: Some(10),
                ..Default::default()
            },
        }),
        organizer: MsgraphField::Set(MsgraphRecipient {
            email_address: MsgraphEmailAddress {
                name: Some("Alice".into()),
                address: Some("alice@x.org".into()),
            },
        }),
        attendees: MsgraphField::Set(vec![MsgraphAttendee {
            attendee_type: Some(MsgraphAttendeeType::Optional),
            status: Some(MsgraphResponseStatus {
                response: Some(MsgraphResponseType::Accepted),
                time: None,
            }),
            email_address: Some(MsgraphEmailAddress {
                name: Some("Bob".into()),
                address: Some("bob@x.org".into()),
            }),
        }]),
        show_as: MsgraphField::Set(MsgraphFreeBusyStatus::Tentative),
        is_reminder_on: MsgraphField::Set(true),
        reminder_minutes_before_start: MsgraphField::Set(15),
        cancelled_occurrences: vec!["OID.SM1.2026-08-21".into()],
        ..Default::default()
    }
}

#[test]
fn a_stashed_alarm_reads_back_whole() {
    let doc = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a\r\n\
        DTSTART:20261120T090000Z\r\nDTEND:20261120T100000Z\r\nSUMMARY:Review\r\n\
        BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\n\
        BEGIN:VALARM\r\nACTION:EMAIL\r\nTRIGGER:-PT1H\r\nSUMMARY:Soon\r\nEND:VALARM\r\n\
        END:VEVENT\r\nEND:VCALENDAR\r\n";

    let ical = MsgraphEvent::from_ical(doc.as_bytes()).unwrap().to_ical();

    assert!(ical.contains(
        "SUMMARY:Review\r\nBEGIN:VALARM\r\nACTION:EMAIL\r\nTRIGGER:-PT1H\r\nSUMMARY:Soon\r\n\
         END:VALARM\r\n"
    ));
}

#[test]
fn a_windows_zoned_series_projects_with_its_rule_and_zone() {
    let ical = master().to_ical();

    assert!(ical.contains("UID:040000008200E0\r\n"), "{ical}");
    assert!(
        ical.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("DTSTART;TZID=Europe/Paris:20260814T090000\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("DTEND;TZID=Europe/Paris:20260814T091500\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,FR;WKST=MO;COUNT=10\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("EXDATE;TZID=Europe/Paris:20260821T090000\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("ORGANIZER;CN=Alice:mailto:alice@x.org\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains(
            "ATTENDEE;CN=Bob;ROLE=OPT-PARTICIPANT;PARTSTAT=ACCEPTED:mailto:bob@x.org\r\n"
        ),
        "{ical}"
    );
    assert!(
        ical.contains("X-MICROSOFT-CDO-BUSYSTATUS:TENTATIVE\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\n"),
        "{ical}"
    );
}

#[test]
fn an_exception_carries_the_series_uid_and_its_original_start() {
    let exception = MsgraphEvent {
        id: "EX1".into(),
        ical_uid: Some("other".into()),
        event_type: Some(MsgraphEventType::Exception),
        series_master_id: Some("SM1".into()),
        // NOTE: 07:00 UTC is 09:00 in Paris in summer.
        original_start: Some("2026-08-17T07:00:00Z".into()),
        subject: MsgraphField::Set("Stand-up, moved".into()),
        start: MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-08-17T10:00:00.0000000".into(),
            time_zone: Some("Romance Standard Time".into()),
        }),
        ..Default::default()
    };

    let ical = master().to_ical_series(&[&exception]);

    assert_eq!(ical.matches("BEGIN:VEVENT").count(), 2, "{ical}");
    assert_eq!(ical.matches("UID:040000008200E0\r\n").count(), 2, "{ical}");
    assert!(
        ical.contains("RECURRENCE-ID;TZID=Europe/Paris:20260817T090000\r\n"),
        "{ical}"
    );
    assert_eq!(ical.matches("RRULE:FREQ=WEEKLY").count(), 1, "{ical}");
}

#[test]
fn a_global_object_id_gives_back_the_uid_it_wraps() {
    let uid = "moa-989f00ad5db6989f00ad5db6@moa";
    assert_eq!(original_uid(WRAPPED), uid);
    assert_eq!(original_uid(&WRAPPED.to_lowercase()), uid);

    // NOTE: Exchange's own id, nothing wrapped inside.
    let minted = "040000008200E00074C5B7101A82E0080000000088DCD2137A53DD01000000000000000010000000F70EDDABBC4DD5439803DF5489114F0B";
    assert_eq!(original_uid(minted), minted);
    assert_eq!(original_uid("040000008200E0"), "040000008200E0");
    assert_eq!(original_uid("urn:uuid:4fbe8971"), "urn:uuid:4fbe8971");
    // NOTE: a size running past the end is not trusted.
    assert_eq!(
        original_uid(&WRAPPED[..WRAPPED.len() - 4]),
        &WRAPPED[..WRAPPED.len() - 4]
    );
}

#[test]
fn an_invitation_taken_in_by_mail_keeps_the_organizer_uid() {
    let mut event = master();
    event.ical_uid = Some(WRAPPED.into());
    let exception = MsgraphEvent {
        id: "EX1".into(),
        ical_uid: Some(WRAPPED.into()),
        event_type: Some(MsgraphEventType::Exception),
        series_master_id: Some("SM1".into()),
        original_start: Some("2026-08-17T07:00:00Z".into()),
        ..Default::default()
    };

    let ical = event.to_ical_series(&[&exception]);

    assert_eq!(
        ical.matches("UID:moa-989f00ad5db6989f00ad5db6@moa\r\n")
            .count(),
        2,
        "{ical}"
    );
}

#[test]
fn an_occurrence_is_told_by_the_recurrence_id_the_projection_writes() {
    // NOTE: 07:00 UTC is 09:00 in Paris in summer.
    assert_eq!(
        master().recurrence_id_of("2026-08-17T07:00:00Z").as_deref(),
        Some("20260817T090000")
    );
    assert_eq!(
        master()
            .recurrence_id_of("2026-08-17T07:00:00.0000000Z")
            .as_deref(),
        Some("20260817T090000")
    );

    let mut all_day = master();
    all_day.is_all_day = MsgraphField::Set(true);
    assert_eq!(
        all_day.recurrence_id_of("2026-08-17T00:00:00Z").as_deref(),
        Some("20260817")
    );

    assert_eq!(master().recurrence_id_of("not a time"), None);
}

#[test]
fn an_all_day_event_projects_as_dates_and_back() {
    let event = MsgraphEvent {
        id: "AD1".into(),
        subject: MsgraphField::Set("Holiday".into()),
        is_all_day: MsgraphField::Set(true),
        start: MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-08-14T00:00:00.0000000".into(),
            time_zone: Some("UTC".into()),
        }),
        end: MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: "2026-08-15T00:00:00.0000000".into(),
            time_zone: Some("UTC".into()),
        }),
        ..Default::default()
    };

    let ical = event.to_ical();
    assert!(ical.contains("DTSTART;VALUE=DATE:20260814\r\n"), "{ical}");
    assert!(ical.contains("DTEND;VALUE=DATE:20260815\r\n"), "{ical}");

    let back = MsgraphEvent::from_ical(ical.as_bytes()).unwrap();
    assert_eq!(back.is_all_day.as_option(), Some(&true));
    assert_eq!(
        back.start.as_option().map(|start| start.date_time.as_str()),
        Some("2026-08-14T00:00:00")
    );
}

#[test]
fn a_relative_monthly_rule_round_trips_through_its_index() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:u1\r\n",
        "DTSTART:20260827T120000Z\r\nDTEND:20260827T130000Z\r\n",
        "RRULE:FREQ=MONTHLY;BYDAY=TH;BYSETPOS=-1\r\n",
        "END:VEVENT\r\nEND:VCALENDAR\r\n",
    );

    let event = MsgraphEvent::from_ical(ical.as_bytes()).unwrap();
    let recurrence = event.recurrence.as_option().unwrap();
    assert_eq!(
        recurrence.pattern.pattern_type,
        Some(MsgraphRecurrencePatternType::RelativeMonthly)
    );
    assert_eq!(recurrence.pattern.index, Some(MsgraphWeekIndex::Last));

    let back = event.to_ical();
    assert!(
        back.contains("RRULE:FREQ=MONTHLY;BYDAY=TH;BYSETPOS=-1\r\n"),
        "{back}"
    );
}

#[test]
fn an_end_date_ends_at_midnight_in_the_series_zone() {
    let mut event = master();
    if let MsgraphField::Set(recurrence) = &mut event.recurrence {
        recurrence.range = MsgraphRecurrenceRange {
            range_type: Some(MsgraphRecurrenceRangeType::EndDate),
            start_date: Some("2026-08-14".into()),
            end_date: Some("2026-09-30".into()),
            recurrence_time_zone: Some("Romance Standard Time".into()),
            ..Default::default()
        };
    }

    // NOTE: the end of 30 September in Paris, UTC+2 in summer.
    assert!(event.to_ical().contains(";UNTIL=20260930T215959Z\r\n"));
}

#[test]
fn a_series_is_bounded_by_its_range_type_not_the_sentinel_end() {
    let bounds = |range_type, interval| {
        let recurrence = MsgraphPatternedRecurrence {
            pattern: MsgraphRecurrencePattern {
                pattern_type: Some(MsgraphRecurrencePatternType::Weekly),
                interval,
                ..Default::default()
            },
            range: MsgraphRecurrenceRange {
                range_type: Some(range_type),
                start_date: Some("2026-09-28".into()),
                end_date: Some("0001-01-01".into()),
                number_of_occurrences: Some(11),
                ..Default::default()
            },
        };
        recurrence
            .bounds()
            .map(|(start, end)| (start.to_string(), end.map(|end| end.to_string())))
    };

    let start = String::from("2026-09-28");
    assert_eq!(
        bounds(MsgraphRecurrenceRangeType::Numbered, None),
        Some((start.clone(), Some("2026-12-14".into()))),
    );
    assert_eq!(
        bounds(MsgraphRecurrenceRangeType::Numbered, Some(2)),
        Some((start.clone(), Some("2027-03-01".into()))),
    );
    assert_eq!(
        bounds(MsgraphRecurrenceRangeType::NoEnd, None),
        Some((start.clone(), None)),
    );
    assert_eq!(
        bounds(MsgraphRecurrenceRangeType::EndDate, None),
        Some((start, Some("0001-01-01".into()))),
    );
}

/// A weekly series over `start` and `end`, Graph's sentinel standing
/// for no end, numbered ones taking eleven occurrences.
fn weekly(
    range_type: MsgraphRecurrenceRangeType,
    start: &str,
    end: &str,
) -> MsgraphPatternedRecurrence {
    MsgraphPatternedRecurrence {
        pattern: MsgraphRecurrencePattern {
            pattern_type: Some(MsgraphRecurrencePatternType::Weekly),
            ..Default::default()
        },
        range: MsgraphRecurrenceRange {
            range_type: Some(range_type),
            start_date: Some(start.into()),
            end_date: Some(end.into()),
            number_of_occurrences: Some(11),
            ..Default::default()
        },
    }
}

fn windows(recurrence: &MsgraphPatternedRecurrence, from: &str, to: &str) -> Vec<(String, String)> {
    let within = (from.parse().unwrap(), to.parse().unwrap());
    recurrence.instance_windows(within).unwrap()
}

fn window(from: &str, to: &str) -> (String, String) {
    (format!("{from}T00:00:00Z"), format!("{to}T00:00:00Z"))
}

#[test]
fn a_bounded_series_inside_the_range_is_one_window() {
    let series = weekly(
        MsgraphRecurrenceRangeType::EndDate,
        "2026-08-14",
        "2026-09-30",
    );
    assert_eq!(
        windows(&series, "2021-11-15", "2031-11-15"),
        [window("2026-08-14", "2026-10-01")],
    );
}

#[test]
fn a_series_over_five_years_is_cut_in_windows_graph_accepts() {
    let series = weekly(
        MsgraphRecurrenceRangeType::EndDate,
        "2020-01-01",
        "2031-12-31",
    );
    let windows = windows(&series, "2000-01-01", "2040-01-01");
    assert_eq!(
        windows,
        [
            window("2020-01-01", "2024-12-31"),
            window("2024-12-31", "2029-12-30"),
            window("2029-12-30", "2032-01-01"),
        ],
    );

    for (from, to) in &windows {
        let from: Timestamp = from.parse().unwrap();
        let to: Timestamp = to.parse().unwrap();
        let limit = from
            .to_zoned_datetime(TimeZone::UTC)
            .checked_add(Span::new().years(MSGRAPH_INSTANCES_MAX_YEARS))
            .unwrap()
            .timestamp();
        assert!(to < limit, "{from} to {to} spans five years or more");
    }
}

#[test]
fn an_open_ended_series_ends_where_the_range_does() {
    let series = weekly(
        MsgraphRecurrenceRangeType::NoEnd,
        "2019-01-07",
        "0001-01-01",
    );
    assert_eq!(
        windows(&series, "2021-11-15", "2031-11-15"),
        [
            window("2021-11-15", "2026-11-14"),
            window("2026-11-14", "2031-11-13"),
            window("2031-11-13", "2031-11-15"),
        ],
    );
}

#[test]
fn a_series_the_range_does_not_meet_has_no_window() {
    let past = weekly(
        MsgraphRecurrenceRangeType::EndDate,
        "2010-01-04",
        "2012-12-31",
    );
    assert_eq!(windows(&past, "2021-11-15", "2031-11-15"), []);

    let ahead = weekly(
        MsgraphRecurrenceRangeType::NoEnd,
        "2031-11-15",
        "0001-01-01",
    );
    assert_eq!(windows(&ahead, "2021-11-15", "2031-11-15"), []);
}

#[test]
fn the_end_date_of_a_series_is_read_whole() {
    let series = weekly(
        MsgraphRecurrenceRangeType::EndDate,
        "2020-01-06",
        "2021-11-15",
    );
    assert_eq!(
        windows(&series, "2021-11-15", "2031-11-15"),
        [window("2021-11-15", "2021-11-16")],
    );

    // NOTE: the range ends at the midnight starting its last date.
    let series = weekly(
        MsgraphRecurrenceRangeType::EndDate,
        "2026-08-14",
        "2026-09-30",
    );
    assert_eq!(
        windows(&series, "2026-01-01", "2026-09-30"),
        [window("2026-08-14", "2026-09-30")],
    );
}

#[test]
fn a_numbered_series_is_bounded_by_its_occurrences() {
    let series = weekly(
        MsgraphRecurrenceRangeType::Numbered,
        "2026-09-28",
        "0001-01-01",
    );
    assert_eq!(
        windows(&series, "2021-11-15", "2031-11-15"),
        [window("2026-09-28", "2026-12-15")],
    );
}

#[test]
fn a_series_whose_bounds_do_not_read_has_no_windows() {
    let mut series = weekly(
        MsgraphRecurrenceRangeType::EndDate,
        "2026-08-14",
        "2026-09-30",
    );
    series.range.start_date = None;
    let within = ("2021-11-15".parse().unwrap(), "2031-11-15".parse().unwrap());
    assert_eq!(series.instance_windows(within), None);
}

#[test]
fn what_graph_cannot_hold_is_refused_by_name() {
    let with = |props: &str| {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:u1\r\n{props}END:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };

    let hourly =
        with("DTSTART:20260814T090000Z\r\nDTEND:20260814T100000Z\r\nRRULE:FREQ=HOURLY\r\n");
    let floating = with("DTSTART:20260814T090000\r\nDTEND:20260814T100000\r\n");
    let todo =
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTODO\r\nUID:t\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    assert!(matches!(
        MsgraphEvent::from_ical(hourly.as_bytes()),
        Err(MsgraphEventIcalError::UnsupportedRecurrence(_))
    ));
    assert!(matches!(
        MsgraphEvent::from_ical(floating.as_bytes()),
        Err(MsgraphEventIcalError::NoZonedStart)
    ));
    assert!(matches!(
        MsgraphEvent::from_ical(todo.as_bytes()),
        Err(MsgraphEventIcalError::NotAnEvent(name)) if name == "VTODO"
    ));
}

#[test]
fn a_duration_gives_the_end() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:u1\r\n",
        "DTSTART;TZID=Europe/Paris:20260814T090000\r\nDURATION:PT1H30M\r\n",
        "END:VEVENT\r\nEND:VCALENDAR\r\n",
    );

    let event = MsgraphEvent::from_ical(ical.as_bytes()).unwrap();
    let end = event.end.as_option().unwrap();
    assert_eq!(end.date_time, "2026-08-14T10:30:00");
    assert_eq!(end.time_zone.as_deref(), Some("Europe/Paris"));
}

#[test]
fn the_uid_and_the_remainder_ride_the_stash() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:urn:uuid:4fbe8971\r\n",
        "DTSTART:20260814T090000Z\r\nDTEND:20260814T100000Z\r\nSUMMARY:Lunch\r\n",
        "X-CUSTOM;X-P=1:kept\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    );

    let mut event = MsgraphEvent::create_from_ical(ical.as_bytes()).unwrap();
    assert_eq!(event.stashed_uid().as_deref(), Some("urn:uuid:4fbe8971"));

    // NOTE: what Graph hands back after the create: its own ids, and
    // the stash it was given.
    event.id = "EV9".into();
    event.ical_uid = Some("040000008200E0".into());
    let back = event.to_ical();

    assert!(back.contains("UID:urn:uuid:4fbe8971\r\n"), "{back}");
    assert!(!back.contains("UID:040000008200E0"), "{back}");
    assert!(back.contains("X-CUSTOM;X-P=1:kept\r\n"), "{back}");
}

/// A document whose VEVENT holds `extra`, its lines ended by `eol`.
fn stashing(extra: &[u8], eol: &str) -> Vec<u8> {
    let head = [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "BEGIN:VEVENT",
        "DTSTART:20261120T090000Z",
        "DTEND:20261120T100000Z",
        "",
    ]
    .join(eol);
    let tail = ["", "END:VEVENT", "END:VCALENDAR", ""].join(eol);

    [head.as_bytes(), extra, tail.as_bytes()].concat()
}

#[test]
fn a_fold_inside_a_character_is_stashed_whole() {
    let line = format!("X-CUSTOM:{}", sample(120));

    for width in 1..=75 {
        let chunks: Vec<&[u8]> = line.as_bytes().chunks(width).collect();
        let doc = stashing(&chunks.join(b"\r\n ".as_slice()), "\r\n");
        let event = MsgraphEvent::from_ical(&doc).unwrap();

        let back = unfolded(&event.to_ical());
        assert!(back.contains(&line), "width {width}: {back:?}");
    }
}

#[test]
fn a_folded_uid_reads_back_whole() {
    let uid = "040000008200E00074C5B7101A82".repeat(4);
    let line = format!("UID:{uid}");
    let doc = stashing(folded(&line, 75, "\r\n").as_bytes(), "\r\n");

    let event = MsgraphEvent::from_ical(&doc).unwrap();

    assert_eq!(event.stashed_uid().as_deref(), Some(uid.as_str()));
    assert!(unfolded(&event.to_ical()).contains(&line));
}

#[test]
fn a_stash_stored_folded_reads_back_whole() {
    let uid = format!("UID:{}", "040000008200E00074C5B7101A82".repeat(4));

    for head in UNMANAGED {
        for len in 0..=160 {
            let line = format!("{head}:{}", sample(len));

            for width in [1, 2, 3, 7, 74, 75, 76] {
                for eol in ["\r\n", "\n"] {
                    // NOTE: the stash once held each line as its
                    // writer folded it.
                    let value = [
                        folded(&uid, 75, eol),
                        folded(&line, width, eol),
                        String::from("X-LAST:1"),
                    ]
                    .join("\n");
                    let event = MsgraphEvent {
                        single_value_extended_properties: MsgraphField::Set(vec![
                            MsgraphSingleValueExtendedProperty {
                                id: MSGRAPH_EVENT_STASH_ID.into(),
                                value,
                            },
                        ]),
                        ..master()
                    };

                    assert_eq!(event.stashed_uid().as_deref(), Some(&uid[4..]));

                    let back = unfolded(&event.to_ical());
                    assert!(back.contains(&uid), "width {width}: {back:?}");
                    assert!(back.contains(&line), "width {width}: {back:?}");
                    assert!(back.contains(&String::from("X-LAST:1")), "{back:?}");
                }
            }
        }
    }
}

#[test]
fn a_weekday_that_is_not_ascii_is_refused() {
    for day in ["\u{e9}", "\u{e9}a", "\u{20ac}", "1\u{20ac}", "M\u{e9}"] {
        let rule = format!("FREQ=WEEKLY;BYDAY={day}");
        let doc = stashing(format!("RRULE:{rule}").as_bytes(), "\r\n");

        assert!(matches!(
            MsgraphEvent::from_ical(&doc),
            Err(MsgraphEventIcalError::UnsupportedRecurrence(refused)) if refused == rule
        ));
    }
}

#[test]
fn an_event_without_an_end_takes_the_one_its_start_implies() {
    let with = |props: &str| {
        let doc = format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\n{props}END:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        MsgraphEvent::from_ical(doc.as_bytes())
    };

    // NOTE: RFC 5545 3.6.1: one day for a date, no time for a date-time.
    let day = with("DTSTART;VALUE=DATE:20261225\r\n").unwrap();
    assert_eq!(day.is_all_day, MsgraphField::Set(true));
    assert_eq!(
        day.end.as_option().map(|end| end.date_time.as_str()),
        Some("2026-12-26T00:00:00")
    );

    let instant = with("DTSTART;TZID=Europe/Paris:20261225T090000\r\n").unwrap();
    assert_eq!(instant.end, instant.start);
    assert_eq!(
        instant.end.as_option().map(|end| end.date_time.as_str()),
        Some("2026-12-25T09:00:00")
    );

    assert!(matches!(
        with("DTSTART:20261225T090000Z\r\nDURATION:soon\r\n"),
        Err(MsgraphEventIcalError::NoEnd)
    ));
    assert!(matches!(
        with("DTSTART:20261225T090000Z\r\nDTEND:20261225T100000\r\n"),
        Err(MsgraphEventIcalError::NoEnd)
    ));
}

#[test]
fn an_update_sends_only_what_changed() {
    let base = master().to_ical();
    let edited = base.replace("SUMMARY:Stand-up", "SUMMARY:Daily");

    let patch = MsgraphEvent::update_from_ical(edited.as_bytes(), base.as_bytes()).unwrap();

    assert_eq!(patch.subject.as_option().map(String::as_str), Some("Daily"));
    assert!(patch.start.is_unset());
    assert!(patch.recurrence.is_unset());
    assert!(patch.attendees.is_unset());
    assert!(patch.single_value_extended_properties.is_unset());
}

/// One occurrence of the Monday stand-up, on its own: `hour` is when
/// it starts, and `extra` what else its VEVENT carries.
fn occurrence(hour: &str, summary: &str, extra: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nBEGIN:VEVENT\r\n\
         UID:040000008200E0\r\nRECURRENCE-ID;TZID=Europe/Paris:20260817T090000\r\n\
         DTSTART;TZID=Europe/Paris:20260817T{hour}0000\r\n\
         DTEND;TZID=Europe/Paris:20260817T{hour}1500\r\n\
         SUMMARY:{summary}\r\n{extra}END:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

#[test]
fn an_occurrence_moved_alone_sends_its_new_times() {
    let base = occurrence("09", "Stand-up", "");
    let moved = occurrence("10", "Stand-up", "");

    let patch = MsgraphEvent::instance_update_from_ical(moved.as_bytes(), base.as_bytes())
        .unwrap()
        .unwrap();

    let start = patch.start.as_option().unwrap();
    assert_eq!(start.date_time, "2026-08-17T10:00:00");
    assert_eq!(start.time_zone.as_deref(), Some("Europe/Paris"));
    assert_eq!(
        patch.end.as_option().unwrap().date_time,
        "2026-08-17T10:15:00"
    );
    assert!(patch.subject.is_unset());
    assert!(patch.body.is_unset());
    assert!(patch.attendees.is_unset());
    assert!(patch.recurrence.is_unset());
    assert!(patch.single_value_extended_properties.is_unset());
}

#[test]
fn a_reverted_occurrence_takes_the_series_fields_back() {
    let exception = occurrence("10", "Stand-up, moved", "");
    let plain = occurrence("09", "Stand-up", "");

    let patch = MsgraphEvent::instance_update_from_ical(plain.as_bytes(), exception.as_bytes())
        .unwrap()
        .unwrap();

    assert_eq!(
        patch.subject.as_option().map(String::as_str),
        Some("Stand-up")
    );
    assert_eq!(
        patch.start.as_option().unwrap().date_time,
        "2026-08-17T09:00:00"
    );
}

/// The series' own component carried to an occurrence keeps its rule
/// and its remainder, which belong to the master.
#[test]
fn an_occurrence_as_graph_holds_it_sends_nothing() {
    let held = occurrence("09", "Stand-up", "");
    let carried = occurrence("09", "Stand-up", "RRULE:FREQ=WEEKLY\r\nX-OWN:kept\r\n");

    assert_eq!(
        MsgraphEvent::instance_update_from_ical(held.as_bytes(), held.as_bytes()).unwrap(),
        None
    );
    assert_eq!(
        MsgraphEvent::instance_update_from_ical(carried.as_bytes(), held.as_bytes()).unwrap(),
        None
    );
}

/// A daily series of four from 23 November at 14:00 in Paris, `extra`
/// in its master and `overrides` after it.
fn series(extra: &str, overrides: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nBEGIN:VEVENT\r\n\
         UID:series@x.org\r\nDTSTAMP:20261115T090000Z\r\n\
         DTSTART;TZID=Europe/Paris:20261123T140000\r\n\
         DTEND;TZID=Europe/Paris:20261123T150000\r\n\
         RRULE:FREQ=DAILY;COUNT=4\r\nSUMMARY:Review\r\n{extra}END:VEVENT\r\n\
         {overrides}END:VCALENDAR\r\n"
    )
}

/// The override of the 24 November occurrence, from `start` to `end`
/// o'clock, as `summary`, with `extra`.
fn moved(start: &str, end: &str, summary: &str, extra: &str) -> String {
    format!(
        "BEGIN:VEVENT\r\nUID:series@x.org\r\nDTSTAMP:20261115T090000Z\r\n\
         RECURRENCE-ID;TZID=Europe/Paris:20261124T140000\r\n\
         DTSTART;TZID=Europe/Paris:20261124T{start}0000\r\n\
         DTEND;TZID=Europe/Paris:20261124T{end}0000\r\n\
         SUMMARY:{summary}\r\n{extra}END:VEVENT\r\n"
    )
}

/// The patch an instance change carries, its other actions refused.
fn patch_of(change: &MsgraphEventInstanceChange) -> &MsgraphEvent {
    match &change.action {
        MsgraphEventInstanceAction::Update(patch) => patch,
        action => panic!("a patch, not {action:?}"),
    }
}

/// The wall times an instance patch moves its occurrence to.
fn times(patch: &MsgraphEvent) -> (&str, &str) {
    let start = patch.start.as_option().unwrap();
    let end = patch.end.as_option().unwrap();
    assert_eq!(start.time_zone.as_deref(), Some("Europe/Paris"));
    assert_eq!(end.time_zone.as_deref(), Some("Europe/Paris"));
    (&start.date_time, &end.date_time)
}

#[test]
fn a_series_carries_its_exdate_and_override_to_their_instances() {
    let document = series(EXDATE, &moved("16", "17", "Review", ""));

    let series = MsgraphEventSeries::create_from_ical(document.as_bytes()).unwrap();

    assert_eq!(
        series.master,
        MsgraphEvent::create_from_ical(document.as_bytes()).unwrap()
    );
    assert!(series.left_out.is_empty(), "{:?}", series.left_out);
    let [moved, excluded] = series.instances.as_slice() else {
        panic!("one patch and one delete: {:?}", series.instances);
    };

    assert_eq!(moved.original_start, "2026-11-24T13:00:00Z");
    assert_eq!(moved.window, window("2026-11-23", "2026-11-26"));
    let patch = patch_of(moved);
    assert_eq!(times(patch), ("2026-11-24T16:00:00", "2026-11-24T17:00:00"));
    assert_eq!(
        patch,
        &MsgraphEvent {
            start: patch.start.clone(),
            end: patch.end.clone(),
            ..Default::default()
        },
        "the times alone"
    );

    assert_eq!(excluded.original_start, "2026-11-25T13:00:00Z");
    assert_eq!(excluded.window, window("2026-11-24", "2026-11-27"));
    assert_eq!(excluded.action, MsgraphEventInstanceAction::Delete);
}

#[test]
fn an_occurrence_cancelled_twice_or_by_its_status_is_deleted() {
    let excluded = series(
        "EXDATE;TZID=Europe/Paris:20261124T140000\r\n",
        &moved("16", "17", "Review", ""),
    );
    let cancelled = series("", &moved("14", "15", "Review", "STATUS:CANCELLED\r\n"));

    for document in [excluded, cancelled] {
        let series = MsgraphEventSeries::create_from_ical(document.as_bytes()).unwrap();

        let [change] = series.instances.as_slice() else {
            panic!("one delete: {:?}", series.instances);
        };
        assert_eq!(change.original_start, "2026-11-24T13:00:00Z");
        assert_eq!(change.action, MsgraphEventInstanceAction::Delete);
    }
}

#[test]
fn an_update_writes_what_changed_of_the_instances() {
    let held = "EXDATE;TZID=Europe/Paris:20261126T140000\r\n";
    let base = series(held, &moved("16", "17", "Review", ""));
    let document = series(&format!("{held}{EXDATE}"), &moved("17", "18", "Review", ""));

    let series =
        MsgraphEventSeries::update_from_ical(document.as_bytes(), base.as_bytes()).unwrap();

    assert_eq!(
        series.master,
        MsgraphEvent::update_from_ical(document.as_bytes(), base.as_bytes()).unwrap()
    );
    assert!(series.left_out.is_empty(), "{:?}", series.left_out);
    let [moved, excluded] = series.instances.as_slice() else {
        panic!("one patch and one delete: {:?}", series.instances);
    };

    assert_eq!(moved.original_start, "2026-11-24T13:00:00Z");
    let patch = patch_of(moved);
    assert_eq!(times(patch), ("2026-11-24T17:00:00", "2026-11-24T18:00:00"));
    assert!(patch.subject.is_unset());

    assert_eq!(excluded.original_start, "2026-11-25T13:00:00Z");
    assert_eq!(excluded.action, MsgraphEventInstanceAction::Delete);
}

#[test]
fn a_dropped_override_takes_the_series_back() {
    let base = series("", &moved("16", "17", "Review, moved", ""));
    let document = series("", "");

    let series =
        MsgraphEventSeries::update_from_ical(document.as_bytes(), base.as_bytes()).unwrap();

    let [reverted] = series.instances.as_slice() else {
        panic!("one patch: {:?}", series.instances);
    };
    assert_eq!(reverted.original_start, "2026-11-24T13:00:00Z");
    let patch = patch_of(reverted);
    assert_eq!(times(patch), ("2026-11-24T14:00:00", "2026-11-24T15:00:00"));
    assert_eq!(
        patch.subject.as_option().map(String::as_str),
        Some("Review")
    );
}

#[test]
fn an_update_moving_the_series_writes_its_instances_again() {
    let base = series(EXDATE, &moved("16", "17", "Review", ""));
    let document = series("EXDATE;TZID=Europe/Paris:20261125T150000\r\n", "")
        .replace(
            "DTEND;TZID=Europe/Paris:20261123T150000",
            "DTEND;TZID=Europe/Paris:20261123T160000",
        )
        .replace(
            "DTSTART;TZID=Europe/Paris:20261123T140000",
            "DTSTART;TZID=Europe/Paris:20261123T150000",
        );

    let series =
        MsgraphEventSeries::update_from_ical(document.as_bytes(), base.as_bytes()).unwrap();

    assert!(series.master.start.as_option().is_some());
    assert!(series.left_out.is_empty(), "{:?}", series.left_out);
    let [excluded] = series.instances.as_slice() else {
        panic!("one delete: {:?}", series.instances);
    };
    assert_eq!(excluded.original_start, "2026-11-25T14:00:00Z");
    assert_eq!(excluded.action, MsgraphEventInstanceAction::Delete);
}

#[test]
fn an_override_moved_far_is_listed_where_it_stands() {
    let far = moved("16", "17", "Review", "").replace(
        "DTSTART;TZID=Europe/Paris:20261124T160000",
        "DTSTART;TZID=Europe/Paris:20261204T160000",
    );
    let far = far.replace(
        "DTEND;TZID=Europe/Paris:20261124T170000",
        "DTEND;TZID=Europe/Paris:20261204T170000",
    );
    let base = series("", &far);
    let document = series("", &moved("16", "17", "Review", ""));

    let series =
        MsgraphEventSeries::update_from_ical(document.as_bytes(), base.as_bytes()).unwrap();

    let [moved] = series.instances.as_slice() else {
        panic!("one patch: {:?}", series.instances);
    };
    assert_eq!(moved.window, window("2026-11-23", "2026-12-06"));
}

#[test]
fn what_graph_cannot_hold_of_a_series_is_named() {
    let base = series("EXDATE;TZID=Europe/Paris:20261126T140000\r\n", "");
    let ranged = "BEGIN:VEVENT\r\nUID:series@x.org\r\n\
         RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Paris:20261125T140000\r\n\
         DTSTART;TZID=Europe/Paris:20261125T090000\r\n\
         DTEND;TZID=Europe/Paris:20261125T100000\r\n\
         SUMMARY:Review\r\nEND:VEVENT\r\n";
    let document = series(
        "RDATE;TZID=Europe/Paris:20261201T140000\r\n\
         EXDATE;TZID=Nowhere/Land:20261125T140000\r\n",
        &format!("{}{ranged}", moved("16", "17", "Review", "X-OWN:kept\r\n")),
    );

    let series =
        MsgraphEventSeries::update_from_ical(document.as_bytes(), base.as_bytes()).unwrap();

    let mut left_out = series.left_out.clone();
    left_out.sort();
    assert_eq!(
        left_out,
        [
            "EXDATE;TZID=Europe/Paris:20261126T140000",
            "EXDATE;TZID=Nowhere/Land:20261125T140000",
            "RDATE;TZID=Europe/Paris:20261201T140000",
            "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Paris:20261125T140000",
            "X-OWN:kept",
        ]
    );
    let [moved] = series.instances.as_slice() else {
        panic!("one patch: {:?}", series.instances);
    };
    assert_eq!(moved.original_start, "2026-11-24T13:00:00Z");

    let lone = document.replace("RRULE:FREQ=DAILY;COUNT=4\r\n", "");
    let lone = MsgraphEventSeries::create_from_ical(lone.as_bytes()).unwrap();
    assert!(lone.instances.is_empty(), "{:?}", lone.instances);
    assert!(
        lone.left_out.contains(&String::from(
            "RECURRENCE-ID;TZID=Europe/Paris:20261124T140000"
        )),
        "{:?}",
        lone.left_out
    );
}

#[test]
fn a_change_picks_its_instance_from_a_listing() {
    let listed = |original: &str| MsgraphEvent {
        original_start: Some(original.into()),
        ..Default::default()
    };

    let document = series(EXDATE, "");
    let series = MsgraphEventSeries::create_from_ical(document.as_bytes()).unwrap();
    let [excluded] = series.instances.as_slice() else {
        panic!("one delete: {:?}", series.instances);
    };

    assert!(excluded.is_instance(&listed("2026-11-25T13:00:00Z")));
    assert!(excluded.is_instance(&listed("2026-11-25T13:00:00.0000000Z")));
    assert!(!excluded.is_instance(&listed("2026-11-24T13:00:00Z")));
    assert!(!excluded.is_instance(&MsgraphEvent::default()));

    let all_day = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:days@x.org\r\n\
        DTSTART;VALUE=DATE:20261123\r\nDTEND;VALUE=DATE:20261124\r\n\
        RRULE:FREQ=DAILY;COUNT=4\r\nEXDATE;VALUE=DATE:20261125\r\n\
        SUMMARY:Off\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let series = MsgraphEventSeries::create_from_ical(all_day.as_bytes()).unwrap();
    let [excluded] = series.instances.as_slice() else {
        panic!("one delete: {:?}", series.instances);
    };

    assert_eq!(excluded.original_start, "2026-11-25");
    assert_eq!(excluded.window, window("2026-11-24", "2026-11-27"));
    assert!(excluded.is_instance(&listed("2026-11-25T00:00:00Z")));
    assert!(!excluded.is_instance(&listed("2026-11-24T00:00:00Z")));
}

/// A read Graph answered in UTC, as it does unless asked for a zone.
fn utc_read() -> MsgraphEvent {
    let utc = |date_time: &str| {
        MsgraphField::Set(MsgraphDateTimeTimeZone {
            date_time: date_time.into(),
            time_zone: Some("UTC".into()),
        })
    };

    MsgraphEvent {
        id: "E1".into(),
        start: utc("2030-01-10T09:00:00.0000000"),
        end: utc("2030-01-10T10:00:00.0000000"),
        is_all_day: MsgraphField::Set(false),
        original_start_time_zone: Some("Romance Standard Time".into()),
        original_end_time_zone: Some("Romance Standard Time".into()),
        ..Default::default()
    }
}

#[test]
fn a_utc_read_is_told_in_its_original_zone() {
    let ical = utc_read().to_ical();

    assert!(
        ical.contains("DTSTART;TZID=Europe/Paris:20300110T100000\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("DTEND;TZID=Europe/Paris:20300110T110000\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\n"),
        "{ical}"
    );
}

#[test]
fn an_unknown_original_zone_stays_utc() {
    let mut event = utc_read();
    event.original_start_time_zone = Some("tzone://Microsoft/Custom".into());
    event.original_end_time_zone = Some("tzone://Microsoft/Custom".into());

    let ical = event.to_ical();

    assert!(ical.contains("DTSTART:20300110T090000Z\r\n"), "{ical}");
}

#[test]
fn an_all_day_read_keeps_its_dates() {
    let mut event = utc_read();
    event.is_all_day = MsgraphField::Set(true);
    event.start = MsgraphField::Set(MsgraphDateTimeTimeZone {
        date_time: "2030-01-10T00:00:00.0000000".into(),
        time_zone: Some("UTC".into()),
    });
    event.end = MsgraphField::Set(MsgraphDateTimeTimeZone {
        date_time: "2030-01-11T00:00:00.0000000".into(),
        time_zone: Some("UTC".into()),
    });

    let ical = event.to_ical();

    assert!(ical.contains("DTSTART;VALUE=DATE:20300110\r\n"), "{ical}");
}

/// A read whose text body Exchange turned into HTML, as it always does.
fn html_read() -> String {
    let mut event = utc_read();
    event.body = MsgraphField::Set(MsgraphItemBody {
        content_type: Some(MsgraphBodyType::Html),
        content: Some(
            "<html><body>\r\n<div class=\"PlainText\">old notes</div>\r\n</body></html>".into(),
        ),
    });
    event.to_ical()
}

#[test]
fn an_untouched_description_keeps_the_html() {
    let read = html_read();

    let event = MsgraphEvent::from_ical(read.as_bytes()).unwrap();

    let body = event.body.as_option().unwrap();
    assert_eq!(body.content_type, Some(MsgraphBodyType::Html));
}

#[test]
fn an_edited_description_beats_its_stale_html() {
    let read = html_read();
    let edited = read.replace("DESCRIPTION:old notes", "DESCRIPTION:new notes");
    assert_ne!(edited, read, "the document carries the stripped text");

    let patch = MsgraphEvent::update_from_ical(edited.as_bytes(), read.as_bytes()).unwrap();

    let body = patch.body.as_option().expect("the edit reaches the patch");
    assert_eq!(body.content_type, Some(MsgraphBodyType::Text));
    assert_eq!(body.content.as_deref(), Some("new notes"));
}

/// A document with its description lines, folded ones included, removed.
fn without_description(ical: &str) -> String {
    let mut kept = String::new();
    let mut dropping = false;
    for line in ical.split_inclusive("\r\n") {
        if !line.starts_with(' ') {
            dropping = line.starts_with("DESCRIPTION") || line.starts_with("X-ALT-DESC");
        }
        if !dropping {
            kept.push_str(line);
        }
    }
    kept
}

#[test]
fn an_empty_html_body_matches_a_document_without_description() {
    let mut event = utc_read();
    event.body = MsgraphField::Set(MsgraphItemBody {
        content_type: Some(MsgraphBodyType::Html),
        content: Some("<html><body></body></html>".into()),
    });
    let read = event.to_ical();
    let edited = without_description(&read);

    let patch = MsgraphEvent::update_from_ical(edited.as_bytes(), read.as_bytes()).unwrap();

    assert_eq!(patch.body, MsgraphField::Unset, "no body change to send");
}

#[test]
fn a_cleared_description_sends_an_empty_text_body() {
    let read = html_read();
    let edited = without_description(&read);

    let patch = MsgraphEvent::update_from_ical(edited.as_bytes(), read.as_bytes()).unwrap();

    let body = serde_json::to_value(&patch).unwrap()["body"].clone();
    assert_eq!(body["contentType"], "text", "Graph refuses a null body");
    assert_eq!(body["content"], "");
}

#[test]
fn an_event_without_description_is_created_with_no_body() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:u1\r\n",
        "DTSTART:20260814T090000Z\r\nDTEND:20260814T100000Z\r\nSUMMARY:Lunch\r\n",
        "RRULE:FREQ=WEEKLY;COUNT=3\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    );

    let event = MsgraphEvent::create_from_ical(ical.as_bytes()).unwrap();
    let series = MsgraphEventSeries::create_from_ical(ical.as_bytes()).unwrap();

    let json = serde_json::to_value(&event).unwrap();
    assert!(
        json.get("body").is_none(),
        "Exchange rewrites a body: {json}"
    );
    assert_eq!(series.master.body, MsgraphField::Unset);
}

#[test]
fn an_event_with_description_is_created_with_its_body() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:u1\r\n",
        "DTSTART:20260814T090000Z\r\nDTEND:20260814T100000Z\r\n",
        "DESCRIPTION:notes\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    );

    let event = MsgraphEvent::create_from_ical(ical.as_bytes()).unwrap();

    let body = serde_json::to_value(&event).unwrap()["body"].clone();
    assert_eq!(body["contentType"], "text");
    assert_eq!(body["content"], "notes");
}

#[test]
fn the_expand_clause_names_the_stash() {
    let quoted = format!("'{MSGRAPH_EVENT_STASH_ID}'");
    assert!(MSGRAPH_EVENT_STASH_EXPAND.contains(&quoted));
}
