---
cairn: delta
change: calendars-on-io-pim
---

# Delta

Into cairn/spec/pim.md.

## MODIFIED Requirements

### Requirement: The contract is implemented on the configuration

"every mail and contact capability trait" becomes "every mail, contact and calendar capability trait".

## ADDED Requirements

### Requirement: Calendars are served with the `ical` feature

With `pim` and `ical`, `MsgraphPimConfig` SHALL implement io-pim's calendar and event capabilities on the same `MsgraphSession`, and `CAPABILITIES` SHALL carry their rows after the mail's and the contacts'. Without `ical` the traits SHALL still be implemented, each call refused as unsupported, and their rows be absent. `event_search` SHALL be left out of the rows and refused as unsupported in both cases. `send_updates` and the name of an event to add SHALL be ignored. `event.add.online-meeting` SHALL be declared unserved, a document naming one (events-ical) still asking Graph for it. Reading today, `event_list`, `event_get` and `event_update` SHALL ask the host its wall clock.

#### Scenario: A build without `ical`
- GIVEN the `pim` feature alone
- WHEN `calendar_list` runs
- THEN it fails coded `unsupported`, no request is sent, and no calendar row is declared

### Requirement: Calendars carry a name alone

`calendar_list` SHALL give every calendar in the order of Graph, every page read, the default one as Graph tells it, an empty `hexColor` read as no colour and the id standing for a missing name. `calendar_create` SHALL answer the id Graph gives, whatever the one asked. A description or a colour, given or cleared, SHALL be refused before any request, and an update naming nothing SHALL send none. A refusal under `ErrorFolderExists` SHALL be coded `calendar-duplicate`, a creation wording it over Graph's answer.

#### Scenario: A namesake
- GIVEN a calendar `Work`
- WHEN the caller creates `Work`
- THEN it fails coded `calendar-duplicate`, Graph's 409 kept as a source

### Requirement: A series is one item

An item SHALL be a lone event or a series, under the id of the event or of the master, its etag the `changeKey` and its contents the projection of events-ical. A series SHALL be its master read by id, the only read giving its cancelled occurrences, with its exceptions, read from its instances within the days listed, a day wider either side, else five years either side of today. A series whose range does not read SHALL be given without its exceptions, noted `ExceptionsSkipped`.

#### Scenario: A series with an occurrence moved and one cancelled
- GIVEN a weekly series, its second occurrence cancelled and its third moved
- WHEN `event_list` runs
- THEN one item holds the master with an EXDATE and the moved occurrence with its RECURRENCE-ID

### Requirement: A listing reads the series it answers alone

`event_list` SHALL read every event of the calendar, an event repeated across pages once, one repeated at another version failing the listing. A page SHALL be cut before any series is read again, one place past it being read too. A series that cannot be read again SHALL be an error of its place, coded by Graph's refusal, else `event-unreadable`, and one gone since the listing SHALL be left out. Of a window, a series ending before it or starting on or after its end SHALL be neither read again nor listed; any other event SHALL be, the caller comparing its times. A `UID` SHALL list every event. A kind other than the event SHALL list nothing, no request sent.

#### Scenario: Every series the calendar ever had
- GIVEN a calendar holding a series ended in 2024
- WHEN `event_list` runs with a window of this week
- THEN the series is not read again and not listed

#### Scenario: A series refused on its page
- GIVEN an event, then a series Graph refuses to read (403), then another event
- WHEN `event_list` runs with a `skip` and a `take` of one
- THEN it lists no item, one error of the series coded `permission-denied`, and `more`

### Requirement: An event belongs to its calendar

Graph reads and writes an event by id whatever its calendar: `event_get`, `event_update` and `event_delete` SHALL first ask the calendar for the event and fail coded `event-not-found`, sending nothing else, when Graph answers 404 or 400 `ErrorInvalidIdMalformed`.

#### Scenario: An event of another calendar
- GIVEN an event of the calendar `Work`
- WHEN `event_delete` names it in another calendar
- THEN it fails coded `event-not-found` and no `DELETE` is sent

### Requirement: The version of an event is its `changeKey`

An update or a deletion given a version SHALL compare it with the `changeKey` read just before, and fail coded `precondition-failed` before the write when they differ. Given the contents that version was read with, an update SHALL go through when they differ from the contents of now by their `DTSTAMP` and `LAST-MODIFIED` lines alone, Exchange moving a `changeKey` by itself after a create. No `If-Match` is sent, so a write landing between the two is not caught, which the rows declare as partial. A write SHALL answer the `changeKey` Graph gives, none when it changed occurrences after it.

#### Scenario: A version Exchange moved
- GIVEN an event read at `k1`, which Exchange then restamped to `k2`
- WHEN `event_update` runs with `k1` and the contents read
- THEN the event is patched
- AND the same update without the contents read fails coded `precondition-failed`

### Requirement: A series is written through its instances

`event_add` and `event_update` SHALL write the master, then each occurrence the document cancels or overrides on the instance Graph lists for it, a deletion whose instance is not listed being done and a patch whose instance is not listed refused. Each line Graph cannot hold SHALL be noted `LeftOut`. A create whose occurrence is refused SHALL delete the series again, and note `SeriesLeft` when it cannot; an update whose occurrence is refused SHALL say that the series is updated in part. A write failing SHALL carry its notes in its error. Contents that project onto no event SHALL be refused, before any request for a create.

#### Scenario: A series left behind
- GIVEN Graph refusing an occurrence (403), then the deletion of the series (500)
- WHEN `event_add` runs
- THEN it fails coded `permission-denied`, its notes giving the series left, with its id
