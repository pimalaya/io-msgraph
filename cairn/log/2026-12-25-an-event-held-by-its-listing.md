---
cairn: log
change: calendars-on-io-pim
landed: 2026-12-25
---

# An event is held by the listing of its calendar

Between 2026-12-21 and 2026-12-25 Graph started answering `/calendars/{other}/events/{id}` with a 200 for an event of another calendar, so the guard of `event_get`, `event_update` and `event_delete` let everything through. It now reads the event and looks for it in the calendar's listing filtered on its `iCalUId`, which was checked with raw requests on two scratch calendars: the master of a series is listed, an occurrence is not. A read and an update send as many requests as before, a deletion given no version one more.

The live test of To Do filters its listing of the lists: since 2026-12-17 Graph answers `/todo/lists` empty without a filter on the test mailbox, `$filter` and `delta` being right.

- Spec: pim.md, "An event belongs to its calendar".
