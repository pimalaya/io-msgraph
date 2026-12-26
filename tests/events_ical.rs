//! # Events as iCalendar
//!
//! The one projection test left out of src/v1/rest/users/events/ical.rs:
//! it nearly repeats `a_stashed_alarm_keeps_its_folded_lines` there, and
//! whether to merge or delete it is an owner question
//! (cairn/changes/two-level-tests, question 7).

use io_msgraph::v1::rest::users::events::MsgraphEvent;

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
