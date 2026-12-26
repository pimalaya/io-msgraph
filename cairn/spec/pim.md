---
cairn: spec
capability: pim
status: current
---

# The pim binding

How the `pim` feature serves io-pim's contract: the mail of Microsoft Graph, its contacts with the `vcard` feature and its calendars with the `ical` feature, as a backend, on a session its caller lends.

### Requirement: The contract is implemented on the configuration

`MsgraphPimConfig` SHALL implement io-pim's `PimBackend` with `type Session = MsgraphSession`, and every mail, contact and calendar capability trait of io-pim on it, each method taking `&self`, an `Io<V>`, the `&mut MsgraphSession` its caller lends and the capability's params struct (`PimEnvelopeListParams`, `PimMailboxCreateParams`, `PimFlagWriteParams`, and so on), and giving the capability's output struct (`PimEnvelopes`, `PimMailboxCreated`, `PimFlagged`, and so on). The configuration SHALL hold the mailbox owner (`user_id`), the protocols an `https` connection offers (`alpn`) and the `NetProfile` every request connects with (`profile`), and the binding SHALL keep no state between calls. The capability traits implemented SHALL be io-pim's `Send` variants: every future the binding gives SHALL be `Send`. A capability Graph does not serve keeps the contract's default, answered `Unsupported`.

#### Scenario: Two calls on one lent session
- GIVEN a configuration and a session opened from it
- WHEN the caller lists the envelopes of a folder, then renames it, lending the same session to both
- THEN both run on the session's HTTP layer, and the configuration is unchanged

### Requirement: A session opens on the token in clear

`PimSessionOpen::session_open` SHALL build the session on the token given in clear (a `SecretString`), sent as `Authorization: Bearer <token>`, an empty token when none is given, with the owner, the ALPN and the profile of the configuration, and SHALL ask nothing of the host: a token Graph refuses fails the first request. The binding SHALL ask the host no secret. `session_keep` SHALL ask nothing, the HTTP layer reconnecting itself, and `session_close` SHALL close every connection of the layer, the streams' too, a failure coded `Session`. The session SHALL never read as lost, and `PimSession::handles` SHALL give the handles of every connection its layer holds (io-http's `HttpLayer::handles`).

#### Scenario: Every request connects with the configured profile
- GIVEN a configuration whose profile is `NetProfile(7)`
- WHEN a session opens, then a mailbox is renamed on it
- THEN the open asks no connect, and every connect of the rename carries `NetProfile(7)`

#### Scenario: A token Graph refuses
- GIVEN a session opened on a token Graph answers `401`
- WHEN any capability runs on it
- THEN it fails coded `Secret`, so that the caller forgets the token

### Requirement: A folder name resolved once

A session SHALL keep the folder id each mailbox name, role or id resolved to, and resolve it again without a request; a name Graph does not know SHALL NOT be kept, and is asked again each time. A folder created, renamed or deleted through the binding SHALL make the session forget every id kept.

#### Scenario: One folder named twice, then renamed
- GIVEN a session that listed the envelopes of `Work`
- WHEN it lists them again, then renames the folder, then lists those of the new name
- THEN the second listing resolves nothing, and the third asks Graph for the folder

### Requirement: Graph files every message it sends

`PimSubmit::submit` SHALL send the message in its MIME form (`sendMail`), Graph filing it in Sent Items itself, and give a `PimSubmitOutput` naming no id. The configuration SHALL declare `MessageFile` (partial: Graph files every message it sends in Sent Items itself) beside `MessageAdd` declared unsupported, and `PimMessageAdd::message_file` SHALL succeed whatever mailbox is asked, sending no request and naming no id, while `message_add` SHALL fail coded `Backend`, Graph creating drafts only.

#### Scenario: Filing the copy of a sent message
- GIVEN a message submitted through the binding
- WHEN the caller files its copy in `Sent`
- THEN no request is sent and the output names no id

#### Scenario: Adding a message
- GIVEN any mailbox
- WHEN the caller adds a message to it
- THEN the call fails coded `Backend` and no request is sent

### Requirement: Outputs carry what the caller reads off the backend

A mailbox listing SHALL give no alias resolution (`aliases` empty), Graph naming its folders by id. A flag write SHALL give each flag spelled as it was given (`PimFlagged::spellings`). A failed request SHALL be coded after Graph's refusal: `Secret` for a 401, `QuotaExceeded` for `ErrorQuotaExceeded` or a 507, `RateLimited` for a 429, `PermissionDenied` for a 403, else `Backend`, its causes kept. `MsgraphPimConfig::error_code` SHALL give that code for a request the caller ran itself on the session, without taking the error; the calendar capabilities code two refusals more, `CalendarDuplicate` for `ErrorFolderExists` and `PreconditionFailed` for a 412, which `MsgraphPimConfig::calendar_error_code` (`ical` feature) SHALL give over the others.

#### Scenario: A throttled rename
- GIVEN a mailbox rename whose update Graph answers `429`
- WHEN its error is read
- THEN it is coded `RateLimited`

### Requirement: Contacts are served with the `vcard` feature

With `pim` and `vcard`, `MsgraphPimConfig` SHALL implement io-pim's address book and card capabilities on the same `MsgraphSession`, and `CAPABILITIES` SHALL carry their rows after the mail's. Without `vcard` the traits SHALL still be implemented, each call refused as unsupported, and their rows be absent. `card_search` SHALL be left out of the rows and refused as unsupported in both cases, the caller matching the cards it lists.

#### Scenario: A build without `vcard`
- GIVEN the `pim` feature alone
- WHEN `addressbook_list` runs
- THEN it fails coded `unsupported`, no request is sent, and no contact row is declared

### Requirement: Address books are the contact folders

`addressbook_list` SHALL give the default Contacts folder first, under the id `contacts` and as the default one, Graph not listing it, then every contact folder breadth first whatever its depth, every page of each listing read, the id standing for a missing name. `addressbook_create` SHALL answer the id Graph gives, whatever the one asked. A description or a colour, given or cleared, and an update or a deletion of the default folder SHALL be refused before any request, and an update naming nothing SHALL send none. A creation Graph refuses as `ErrorFolderExists` SHALL be coded `addressbook-duplicate`, and a folder it does not know (404, or 400 `ErrorInvalidIdMalformed`) `addressbook-not-found`, Graph's answer kept as sources.

#### Scenario: A namesake
- GIVEN an address book `Work`
- WHEN the caller creates `Work`
- THEN Graph's 409 `ErrorFolderExists` is coded `addressbook-duplicate`

### Requirement: Cards are asked by page

`card_list` SHALL ask Graph for the page alone, `$skip` past the cards before it and `$top` one more than it holds, 100 at most, and follow a next link only until that one is held, `more` telling whether it was. Nothing SHALL be kept from page to page. A failed request SHALL fail the listing whole.

#### Scenario: A short answer
- GIVEN a `take` of two, Graph answering one contact and a next link
- WHEN `card_list` runs
- THEN the next link is followed, and no further one once three contacts are held

### Requirement: A card belongs to its address book

Graph reads and writes a contact by id whatever its folder: `card_get`, `card_update` and `card_delete` SHALL read the contact first and fail coded `card-not-found`, sending no write, unless its `parentFolderId` is the address book. For the default folder, that parent SHALL be the one of the first folder Graph lists, any when it lists none.

#### Scenario: A card of another folder
- GIVEN a contact filed in the folder `Work`
- WHEN `card_delete` names it in `contacts`
- THEN it fails coded `card-not-found` and no `DELETE` is sent

### Requirement: The version of a card is its `changeKey`

The etag of a card SHALL be its `changeKey`. An update or a deletion given a version SHALL compare it with the one read just before, the double quotes around either ignored, and fail coded `precondition-failed` before the write when they differ. Given none, it SHALL go through. No `If-Match` is sent, so a write landing between the two is not caught, which the rows declare as partial.

#### Scenario: A stale version
- GIVEN a card at the version `k1`
- WHEN `card_update` runs with `if_match` `k0`
- THEN one `GET` is sent and the call fails coded `precondition-failed`

### Requirement: What a write leaves out is noted

`card_update` SHALL patch the fields the vCard changes, a null for each one it drops, and leave the others out. `card_add` and `card_update` SHALL give a `PimNote::TooLong` naming each property the projection leaves out as too long for the stash (contacts-vcard). Contents that are not UTF-8 SHALL be refused before any request, and so SHALL contents to add that are no vCard.

#### Scenario: A large photo
- GIVEN a vCard whose PHOTO is 9 KiB
- WHEN `card_add` runs
- THEN the contact is created without it and the output notes `TooLong("PHOTO")`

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

Graph reads and writes an event by id whatever its calendar, and answers it through any calendar asked: `event_get`, `event_update` and `event_delete` SHALL first read the event, then list the calendar filtered on its `iCalUId`, and fail coded `event-not-found`, sending no write, unless that listing holds its id. An event naming a `seriesMasterId` SHALL be looked for by its master, a calendar listing no occurrence. Either read answered 404 or 400 `ErrorInvalidIdMalformed` SHALL fail the same way.

#### Scenario: An event of another calendar
- GIVEN an event of the calendar `Work`
- WHEN `event_delete` names it in another calendar
- THEN it fails coded `event-not-found` and no `DELETE` is sent

#### Scenario: An occurrence of a series
- GIVEN an occurrence of a series of the calendar `Work`
- WHEN `event_get` names it in `Work`
- THEN its master is read, found in `Work`, and the occurrence is given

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
