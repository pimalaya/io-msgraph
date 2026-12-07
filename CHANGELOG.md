# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- **BREAKING**: Ported the crate onto [io-free](https://github.com/pimalaya/io-free) and io-http's exchange request. Every coroutine is now an `async fn(io, ..)` asking io-http's `HttpSend` of its host, in place of `MsgraphCoroutine::resume` with the `WantsRead` and `WantsWrite` yields. `MsgraphFooBar::new(..)` becomes `msgraph_foo_bar(io, ..)`, its other arguments unchanged (`MsgraphMailFolderGet` is `msgraph_mail_folder_get`, `MsgraphPageGet` is `msgraph_page_get`, `MsgraphBatch` is `msgraph_batch`, and so on); a second constructor becomes a function of its own (`MsgraphMessagesDelta::from_link` is `msgraph_messages_delta_from_link`, `with_params` is `msgraph_messages_delta_with_params`), and the `max_page_size` builder a last `max_page_size: Option<u32>` argument of the functions of the coroutines that had it (contacts, events, messages and To Do listings and delta rounds, pages). The `coroutine` module and `msgraph_try!` are gone. A host answers the requests with io-http's layer, or with an HTTP stack of its own; every request carries the default `NetProfile`.
- **BREAKING**: Split `MsgraphSend` into `MsgraphRequest`, the request builder (`get`, `delete`, `post_json`, `patch_json`, `post_text`, `with_method`, `header`, `max_page_size`, plus `get_bytes` for a `$value` endpoint), and `msgraph_send(io, request)`, sending it with one `HttpSend` and parsing its JSON; `msgraph_send_bytes(io, request, max_body_len)` gives a raw body, bounded by its caller.
- **BREAKING**: Removed `keep_alive` from `MsgraphSendOutput` and `MsgraphApiError`: connections are the host's.
- **BREAKING**: Changed `MsgraphSendError::Send` to embed io-http's `HttpSendError` (`Connect` before any byte was written, `Net` once the exchange started, `Send` for what the exchange read) in place of `Http11SendError`; a request the host cannot serialise still reads as `InvalidRequest`. `UnexpectedRedirect` carries the URL the redirect points to, shown by its message and its `Debug` through io-http's `HttpUrlLog` (userinfo marked `[REDACTED]@`, query values redacted behind their keys, no fragment). `MsgraphSendError::http_send_error` gives the exchange failure, `None` for a request refused before any byte of it was sent (`HttpSendError::is_refused`, an `ftp://` URL say).
- **BREAKING**: Replaced the blocking client by the `MsgraphClient` and `MsgraphClientAsync` trait pair, every former `MsgraphClientStd` operation a default method over `run`, `http_auth` (the whole `Authorization` header value, a `SecretString`) and `user_id`, plus `raw` for a `MsgraphRequest` of the caller's (`MsgraphClientAsync` requiring `Send` only, its futures `Send`); a caller calling an operation imports the trait. `MsgraphClientStd` implements it over io-http's `HttpClientStd` on pimalaya-stream's `NetHost`, one connection kept per origin, opened at the first request and reopened once the server closed it. `MsgraphClientStd::new(token, opts)` takes no stream and opens nothing; `connect`, `set_stream`, `run` over a `MsgraphCoroutine`, the `stream` field, the `MsgraphStream` trait and the `Tls` re-export are gone. `MsgraphClientStdError` is renamed `MsgraphClientError`, with `Send` and `Transport` (a failure of an implementor's own transport) only, and `http_send_error`, the HTTP exchange failure found through the source chain with io-http's `http_send_error`, `None` for a refusal. The pair, `MsgraphClientError` and `IO` build under the `client` feature with no std, `MsgraphClientStd` and its options under `std`.
- **BREAKING**: Removed the `rustls-ring`, `rustls-aws`, `native-tls` and `vendored` features, and the `anyhow` dependency: an application picks its TLS provider on pimalaya-stream. `default` is now `["client", "std"]`; `client` pulls io-free, io-http, base64-codec, log, secrecy and url, `std` io-http's `std` and pimalaya-stream with `net`.
- **BREAKING**: Renamed `MsgraphClientStdConnectOptions` to `MsgraphClientOptions`, the options holding no blocking runtime (`Std` names the runtime of an implementation only), and added its `read_timeout`, 60 s by default (io-http's `HTTP_READ_TIMEOUT`), bounding each read, connect, TLS handshake and write, each socket operation having the whole timeout; a caller building the options as a struct literal adds the field or `..Default::default()`.
- **BREAKING**: Split `v1::client` by concern, with no re-export: `MsgraphClientError` is now `v1::client::error::MsgraphClientError`, `MsgraphClientOptions` `v1::client::connect::MsgraphClientOptions` and `MsgraphClientStd` `v1::client::std::MsgraphClientStd`; the traits and `IO` stay in `v1::client`.
- **BREAKING**: Changed every coroutine and `MsgraphRequest` builder taking `auth: &HttpAuthBearer` to take `http_auth: &SecretString`, the whole `Authorization` header value: write `&SecretString::from(format!("Bearer {token}"))`. A value holding a line break is still refused before any byte is written (`InvalidRequest`). `secrecy` joins the `client` dependencies.
- **BREAKING**: Changed `MsgraphClientStd::new` to take the header value as a `SecretString` in place of `token: impl ToString` (`MsgraphClientStd::new(SecretString::from(format!("Bearer {token}")), opts)`); its public field `auth: HttpAuthBearer` is now `http_auth: SecretString`.
- **BREAKING**: Renamed the coroutines, client methods and types named after them to singular targets, as every list of the family is (the module paths, which mirror Graph's REST segments, stay): `msgraph_attachments_list` is now `msgraph_attachment_list`, `msgraph_calendars_list` `msgraph_calendar_list`, `msgraph_checklist_items_list` `msgraph_checklist_item_list`, `msgraph_contact_child_folders_list` `msgraph_contact_child_folder_list`, `msgraph_contact_folders_list` `msgraph_contact_folder_list`, `msgraph_contacts_delta` `msgraph_contact_delta`, `msgraph_contacts_delta_from_link` `msgraph_contact_delta_from_link`, `msgraph_contacts_list` `msgraph_contact_list`, `msgraph_event_instances` `msgraph_event_instance_list`, `msgraph_events_delta` `msgraph_event_delta`, `msgraph_events_delta_from_link` `msgraph_event_delta_from_link`, `msgraph_events_list` `msgraph_event_list`, `msgraph_events_list_from_link` `msgraph_event_list_from_link`, `msgraph_mail_child_folders_list` `msgraph_mail_child_folder_list`, `msgraph_mail_folders_list` `msgraph_mail_folder_list`, `msgraph_messages_delta` `msgraph_message_delta`, `msgraph_messages_delta_from_link` `msgraph_message_delta_from_link`, `msgraph_messages_delta_with_params` `msgraph_message_delta_with_params`, `msgraph_messages_list` `msgraph_message_list`, `msgraph_todo_lists_delta` `msgraph_todo_list_delta`, `msgraph_todo_lists_delta_from_link` `msgraph_todo_list_delta_from_link`, `msgraph_todo_lists_list` `msgraph_todo_list_list`, `msgraph_todo_lists_list_from_link` `msgraph_todo_list_list_from_link`, `msgraph_todo_tasks_delta` `msgraph_todo_task_delta`, `msgraph_todo_tasks_delta_from_link` `msgraph_todo_task_delta_from_link`, `msgraph_todo_tasks_list` `msgraph_todo_task_list` and `msgraph_todo_tasks_list_from_link` `msgraph_todo_task_list_from_link`; the client methods drop the `msgraph_` prefix the same way (`message_list`, `mail_folder_list`, `mail_child_folder_list`, `contact_delta_with_page_size`, `event_delta_from_link_with_page_size`, `message_delta_from_link_with_page_size`, `event_instance_list`, and so on). The types follow: `MsgraphAttachmentsListResponse` is now `MsgraphAttachmentListResponse`, and likewise `MsgraphCalendarListParams`, `MsgraphCalendarListResponse`, `MsgraphChecklistItemListResponse`, `MsgraphContactFolderListParams`, `MsgraphContactFolderListResponse`, `MsgraphContactDeltaResponse`, `MsgraphContactListParams`, `MsgraphContactListResponse`, `MsgraphEventDeltaResponse`, `MsgraphEventListParams`, `MsgraphEventListResponse`, `MsgraphMailFolderListParams`, `MsgraphMailFolderListResponse`, `MsgraphMessageDeltaParams`, `MsgraphMessageDeltaResponse`, `MsgraphMessageListParams`, `MsgraphMessageListResponse`, `MsgraphTodoListDeltaResponse`, `MsgraphTodoListListParams`, `MsgraphTodoListListResponse`, `MsgraphTodoTaskDeltaResponse`, `MsgraphTodoTaskListParams` and `MsgraphTodoTaskListResponse`, each the old name with its plural made singular.
- **BREAKING**: Renamed the client method `me` to `user_get`, Target_Verb after the coroutine it runs (`msgraph_user_get`), as the family's trait methods are.
- **BREAKING**: Changed `MsgraphApiError::is_retryable`, and so `MsgraphSendError::is_retryable`, to read a transient 5xx (500, 502, 503, 504) as retryable for a safe method only (GET, HEAD, OPTIONS, TRACE): a PUT or a DELETE answered by one no longer is. A 5xx may come after the request was applied, and a landed delete sent again fails as not found. A throttled answer (429) stays retryable whatever the method; an error read without its method (an inner answer of a batch) is retryable only when throttled.
- **BREAKING**: Changed the messages of `MsgraphSendError::{Send, SerializeRequest, ParseResponse, ParseUrl}` to say their own level only: they no longer repeat the message of the error they wrap, which `source()` alone returns, so a caller prints the whole cause by walking the source chain. `Api` and both variants of `MsgraphClientError` stay transparent. Every error is still written by hand, with no derive crate.
- Raised the minimum supported Rust version from 1.89 to 1.92, the family's single MSRV, the threshold io-imap's and io-smtp's async clients need.
- Redacted the request URL and the paging or delta links the coroutines log, through io-http's `HttpUrlLog`: the userinfo marked `[REDACTED]@`, the query values (Graph's token among them) redacted behind their keys, no fragment. The `Debug` of `MsgraphPage` shows its `next_link` and `delta_link` the same way, the `Debug` of `MsgraphBatchRequest` its `url`, and the `Debug` of `MsgraphBatchResponse` the links of its body, so that the trace of an output, or a caller printing it, shows no token.

### Added

- Added `MsgraphClientStd::http`, the HTTP client underneath, and `MsgraphClientStd::default_alpn`, the ALPN list a Graph TLS handshake offers.
- Added `v1::client::IO`, the vocabulary token every client method runs with.

### Removed

- **BREAKING**: Removed `MsgraphClientError::send_error`: match `MsgraphClientError::Send(err)` instead. `MsgraphSendError::api` stays.
- **BREAKING**: Removed the `v1::query` module for io-http's `rfc3986::query`, the family's one query serializer: `to_query_pairs` is `http_query_serialize`, which returns a `Result`, and `MsgraphQueryError` is `HttpQuerySerializeError`. `client` enables `io-http/serde`, and the serializer no longer builds without `client`. No request changes on the wire.

### Fixed

- Fixed `MsgraphClientStd` offering no protocol through ALPN by default: it copied the empty `tls.rustls.alpn` of the default options into its layer. It offers `http/1.1`, as io-http's `HttpClientStd` does; a non-empty `tls.rustls.alpn` still replaces it.
- Stopped a listing going out without its query parameters when they cannot be flattened into pairs: the thirteen coroutines taking a params struct fail with `MsgraphSendError::InvalidRequest`, which `HttpQuerySerializeError` converts into, and ask nothing. No params struct of the crate can hold such a value today.
- Fixed `cargo build --no-default-features --all-targets`: each integration test declares the feature it needs.
- Stopped logging request bodies: the trace of `msgraph_mail_send`, of the message, event, contact, To Do task and list, calendar, mail folder and contact folder creations and updates printed the whole body they send, `msgraph_attachment_create` the attachment's name and content type, and `msgraph_batch` each call with its headers and body. A coroutine now traces what identifies its request (the ids, the destination folder, the length of an attachment's content), `msgraph_send` the length of the body, and the `Debug` of `MsgraphBatchRequest`, which `msgraph_batch` traces, shows its body as a byte count and redacts the values of its credential headers. A response body is still traced (`out: ...`).

## [0.11.1] - 2026-11-25

### Fixed

- Fixed `MsgraphContact::update_from_vcard` leaving the unchanged display name out of a patch changing a name part (`givenName`, `middleName`, `surname`, `title`, `generation`) or `companyName`: Graph then recomposed `displayName` from the name parts, overwriting the card's own. Such a patch now carries the display name.

## [0.11.0] - 2026-11-24

### Added

- Added `MsgraphEvent::online_meeting_provider` and `MsgraphOnlineMeetingProviderType` (`teamsForBusiness`, `skypeForBusiness`, `skypeForConsumer`, `unknown`, a value this version does not know reading as `unknown`), and the read-only `MsgraphCalendar::allowed_online_meeting_providers` and `default_online_meeting_provider`. **Breaking** for a struct literal without `..Default::default()`.

### Fixed

- Fixed `MsgraphEvent::create_from_ical` (and `MsgraphEventSeries::create_from_ical`) sending an empty text body for an event without DESCRIPTION: Exchange rewrote every such event seconds after its create, so a change queued right after met a server edit. The body is now left out; an update still clears a removed description with an empty text body.

## [0.10.0] - 2026-11-21

### Changed

- Moved to io-http 0.9; `client` enables `io-http/client`.
- **BREAKING**: Renamed the `client` feature, which gated the blocking client and std, to `std`.

  A consumer naming it moves to the new name:

  ```toml
  # before
  io-msgraph = { version = "0.9", default-features = false, features = ["client"] }
  # after
  io-msgraph = { version = "0.10", default-features = false, features = ["std"] }
  ```

- **BREAKING**: Changed the `client` feature to gate the coroutines (`coroutine`, `v1::send`, `v1::page`, `v1::rest::batch` and every operation module under `v1::rest::users`) and the io-http, base64-codec, log and url dependencies.

  It is on by default and implied by `std` and the TLS features. A consumer turning default features off to drive the coroutines itself adds it:

  ```toml
  # before
  io-msgraph = { version = "0.9", default-features = false }
  # after
  io-msgraph = { version = "0.10", default-features = false, features = ["client"] }
  ```

  The vocabulary stays compiled without it: the resource types, `v1::field`, `v1::query`, and the `ical` and `vcard` projections.

## [0.9.4] - 2026-11-19

### Added

- Added `MsgraphCalendarPermanentDelete`, `MsgraphContactFolderPermanentDelete`, `MsgraphMailFolderPermanentDelete` and `MsgraphMessagePermanentDelete`, with their `MsgraphClientStd` methods (`calendar_permanent_delete`, ...): a delete past Deleted Items, where a plain delete leaves the resource.

## [0.9.3] - 2026-11-16

### Changed

- Changed the jiff dependency to 1 and ical-rs to 0.7.1, behind the `ical` feature.

## [0.9.2] - 2026-11-15

### Added

- Added `MsgraphEventSeries` (`ical` feature), a series document cut the way Graph takes it: `create_from_ical` and `update_from_ical` give the master's create body or update patch, the change of each instance the document cancels or overrides, and `left_out`, what Graph cannot hold.

  A write of a series through `MsgraphEvent::create_from_ical` or `update_from_ical` carries the master alone, so its EXDATEs and overrides were lost with no word. Each `MsgraphEventInstanceChange` names its occurrence (`original_start`, the `window` to list it in, `is_instance`) and its `MsgraphEventInstanceAction`: `Delete` for an occurrence cancelled, `Update` with the patch of one overridden. `left_out` names an RDATE, an EXRULE, a RECURRENCE-ID with a RANGE, an occurrence restored, a value in an unknown zone and an override's unmanaged lines.

## [0.9.1] - 2026-11-15

### Added

- Added `MsgraphPatternedRecurrence::instance_windows` (`ical` feature), the windows the instances of a series are read in within a range the caller picks, each the `start` and `end` `event_instances` takes, and `MSGRAPH_INSTANCES_MAX_YEARS`.

  Graph refuses an `instances` listing over more than five years (400 "Maximum number of years: 5"): every window stays under it, an open-ended series ending where the range does.

## [0.9.0] - 2026-11-13

### Changed

- **BREAKING**: Changed the pimalaya-stream dependency to 0.4.

  Its `tls::Tls` moved the trusted certificate from `cert` to `server`, and gained `client`, the certificate presented when the server asks for one (mutual TLS).

- **BREAKING**: Changed the io-http dependency to 0.8.

## [0.8.0] - 2026-11-13

### Added

- Added `path_segment`, percent-encoding a value as one URL path segment.
- Added `MsgraphPage`, the one page every listing and delta round answers: its items, the next link, the delta link and the `@odata.count` a listing asked with `$count` carries.
- Added I/O-free `MsgraphPageGet` coroutine, getting the page a next or a delta link names.

  It gives the listings that had no `from_link` a way to follow their pages.
- Added `MsgraphClientStd::page_get`.
- Added `MsgraphApiError`, the API error of a non-2xx answer: status, code, message, method, `retry_after`, `www_authenticate`, `request_id` and `keep_alive`.
- Added `MsgraphSendError::api`, `MsgraphSendError::retry_after` and `MsgraphSendError::is_throttled`.
- Added `MsgraphSendOutput::headers`, the headers of a 2xx answer. **Breaking** for a struct literal.
- Added `MSGRAPH_ATTACHMENT_MAX_LEN`, the longest content one attachment create request takes.
- Added `MsgraphMessage::internet_message_headers`, the RFC 5322 header fields of a message as `MsgraphInternetMessageHeader` name and value pairs, filled when the request selects `internetMessageHeaders`. **Breaking** for a struct literal without `..Default::default()`.

  The order Graph returns is kept, repeated names too, and no value is interpreted.
- Added `MsgraphContact::generation`, the name suffix of a contact, which the vCard projection reads from and writes to the suffixes of N. **Breaking** for a struct literal without `..Default::default()`.

### Changed

- Changed `user_path` to return a `Result`, refusing an empty, `.` or `..` user id with `MsgraphSendError::InvalidRequest` as `path_segment` does. **Breaking.**
- Changed `MsgraphSendError::Api` to hold a boxed `MsgraphApiError` in place of its three fields. **Breaking.**
- Changed `MsgraphSendError::is_retryable` to look at the method: a 429 is retryable whatever it is, a 500, 502, 503 or 504 for a GET, HEAD, PUT or DELETE only.

  A POST or a PATCH answered by a 5xx may have been applied.
- Changed the fifteen `*ListResponse` and `*DeltaResponse` types to aliases of `MsgraphPage`. **Breaking** for a struct literal or an exhaustive pattern.

  A page without a delta link no longer serialises `@odata.deltaLink` as `null`.
- Changed `MsgraphMessage::to_recipients`, `cc_recipients`, `bcc_recipients` and `reply_to` to `MsgraphField<Vec<MsgraphRecipient>>`, so an update can clear a list with `Set(vec![])`. **Breaking.**
- Changed `MsgraphAttachmentCreate::new` to refuse a content over `MSGRAPH_ATTACHMENT_MAX_LEN` with `MsgraphSendError::InvalidRequest`.
- Changed `MsgraphMessage::categories` to a `MsgraphField<Vec<String>>`, so an update can clear the categories with `Set(vec![])` where an empty list used to be left out of the body. **Breaking.**
- Changed `MsgraphMessageGet::new` and `MsgraphClientStd::message_get` to take a `$select` and an `$expand`, as the event get does. **Breaking.**
- **BREAKING**: Changed the io-http dependency to 0.7.

### Fixed

- Fixed ids holding `/`, `?`, `#` or `%` being spliced raw into the request path, naming another resource: every coroutine now percent-encodes its ids, the user id of `user_path` included, and refuses an empty, `.` or `..` id, or one holding a tab or a line break, with `MsgraphSendError::InvalidRequest`.
- Fixed the event, task and contact projections cutting a folded line at its first fold through the stash, a UID over 71 octets included (requires `ical` or `vcard` feature).

  The stash now holds unfolded lines, and a stash stored folded reads back whole.
- Fixed the UNTIL of an RRULE being sent as its UTC date, which moved the end of a series by one day away from UTC (requires `ical` feature).

  The end date is the one the instant falls on in the zone of the series.
- Fixed RRULEs Graph has no exact pattern for being approximated instead of refused (requires `ical` feature).

  A BYMONTH or a BYMONTHDAY the pattern has no field for, a yearly rule by day or by month day without a BYMONTH, several numbered BYDAY elements, a numbered one beside a bare one or a BYSETPOS, and a weekday named twice answer `UnsupportedRecurrence`.
- Fixed a VEVENT with neither a DTEND nor a DURATION being refused (requires `ical` feature).

  It ends one day after a date start and at its start otherwise (RFC 5545 3.6.1). `MsgraphEventIcalError::NoEnd` now tells a DTEND or a DURATION that gives no end.
- Fixed the vCard projection dropping the suffixes of N (requires `vcard` feature).
- Fixed the vCard projection filing a fax or a pager number in a phone slot (requires `vcard` feature).

  Such a TEL is stashed. Types are also read from a quoted TYPE list and from bare vCard 2.1 parameters.
- Fixed `MsgraphContact::stashed_uid` cutting a UID at its first comma or semicolon (requires `vcard` feature).
- Fixed the DESCRIPTION of an HTML body carrying its style and script text, gluing its paragraphs and reading `&amp;lt;` as `<` (requires `ical` feature).

  Numeric character references, `&quot;` and `&apos;` are read too.

### Security

- Fixed every `from_link` constructor building an authorized request for whatever URL it was given.

  A link off the origin of `MSGRAPH_API_BASE` is refused with `MsgraphSendError::InvalidRequest`, as `MsgraphPageGet` refuses it.
- Fixed an access token, a method or a header holding a line break adding lines to the request.

  The first resume fails with `MsgraphSendError::InvalidRequest`, before any write.
- Fixed the event and task projections panicking on an RRULE whose BYDAY element holds a multi-byte character (requires `ical` feature).

  Such a rule is refused as an unsupported recurrence.

## [0.7.1] - 2026-11-11

### Added

- Added I/O-free To Do task list coroutines `MsgraphTodoListsList`, `MsgraphTodoListGet`, `MsgraphTodoListCreate`, `MsgraphTodoListUpdate`, `MsgraphTodoListDelete` and `MsgraphTodoListsDelta`, over `MsgraphTodoList`.
- Added I/O-free To Do task coroutines `MsgraphTodoTasksList`, `MsgraphTodoTaskGet`, `MsgraphTodoTaskCreate`, `MsgraphTodoTaskUpdate`, `MsgraphTodoTaskDelete` and `MsgraphTodoTasksDelta`, over `MsgraphTodoTask`.

  A task's and a list's `etag` (`@odata.etag`) is their revision. Linked resources come inline, checklist items when expanded.
- Added I/O-free `MsgraphChecklistItemsList` coroutine.
- Added the iCalendar projection of a To Do task, `MsgraphTodoTask::to_ical`, `from_ical`, `create_from_ical`, `update_from_ical` and `stashed_uid` (requires `ical` feature).

  Dates are told in a zone the caller passes, and every line without a Graph field is stashed as events do, read back through `MSGRAPH_TODO_TASK_STASH_EXPAND`.
- Added the To Do methods of `MsgraphClientStd`.

### Fixed

- Fixed `MsgraphEvent::to_ical` scattering the lines of a stashed alarm, an alarm Graph's reminder cannot hold, across the event.

## [0.7.0] - 2026-11-04

### Added

- Added `MsgraphBatchResponse::bytes`, decoding the base64 JSON string Graph answers for a non-JSON inner body (such as `$value` MIME), and `MsgraphBatchResponse::retry_after`, the inner `Retry-After` delay in seconds.

### Changed

- Bumped io-http to 0.6, ical-rs to 0.7 and vcard-rs to 0.6, whose `Http11SendError`, `IcalParseError` and `VcardParseError` `MsgraphSendError::Send`, `MsgraphEventIcalError::Parse` and `MsgraphContactVcardError::Parse` carry. A Graph response over 64 KiB of head or 256 MiB of body now fails with `MsgraphSendError::Send`, and a vCard line built from Graph is folded at 75 octets. **Breaking.**
- Raised the minimum supported Rust version from 1.88 to 1.89.
- Replaced the base64 crate with [base64-codec](https://crates.io/crates/base64-codec) for MIME sends, attachment content and `MsgraphBatchResponse::bytes`.

  It runs on the CPU token the application installs with `simd_cpu::SimdCpu::install_detected`, the portable baseline when none is. `bytes` accepts line breaks, blanks and missing padding, and still refuses any other byte outside the alphabet.

## [0.6.0] - 2026-10-10

### Added

- Added `expand` (`$expand`) to `MsgraphMessagesListParams` and `MsgraphMessagesDeltaParams`, and `MsgraphMessage::single_value_extended_properties`, filled when the request expands them (such as `Integer 0x0E08`, the MAPI message size). **Breaking** for a struct literal without `..Default::default()`.

## [0.5.0] - 2026-10-09

### Added

- Added `MsgraphEvent::instance_update_from_ical` (`ical` feature): the update body of the Graph instance of one occurrence, from a document holding that occurrence alone (an override, or the series' component carried to it to revert an exception) against one holding it as Graph does, `None` when nothing differs. The recurrence and the stash stay on the master. `from_ical` still writes the master alone.
- Added `MsgraphEvent::is_online_meeting`. `from_ical` reads `X-PIMDIR-ONLINE-MEETING:TRUE` (pimdir STORAGE Annex B.1) as `isOnlineMeeting: true`, so Graph creates an online meeting with the calendar's default provider (Teams); `update_from_ical` sends it only when the base did not ask already. The property is never stashed.
- Added page size preference (`Prefer: odata.maxpagesize={n}`): `MsgraphSend::max_page_size` (and `MsgraphSend::header`), and a `max_page_size` builder on `MsgraphMessagesDelta`, `MsgraphContactsDelta`, `MsgraphEventsDelta`, `MsgraphMessagesList`, `MsgraphContactsList` and `MsgraphEventsList`. Graph forgets it across pages, so it is chained on every `from_link` too. Client: `messages_delta_with_params`, `{messages,contacts,events}_delta_from_link_with_page_size`, `contacts_delta_with_page_size`, `events_delta_with_page_size`.
- Added `MsgraphMessagesDeltaParams` (`$select`, `$filter` on `receivedDateTime`, page size) and `MsgraphMessagesDelta::with_params`.

### Changed

- Bumped ical-rs to 0.6, whose `IcalParseError` `MsgraphEventIcalError::Parse` carries. Lines built from Graph are folded at 75 octets. **Breaking.**
- `from_ical` consumes EXDATE instead of stashing it: Graph mints the EXDATEs from `cancelledOccurrences`, which only the deletion of an instance writes, so a stashed copy doubled them on read and outlived an occurrence Graph never removed.
- `to_ical` mints the join link of an online meeting as a standard `CONFERENCE;VALUE=URI;FEATURE=AUDIO,VIDEO` (RFC 7986 5.11) instead of `X-MICROSOFT-SKYPETEAMSMEETINGURL`. `from_ical` drops both, the server value staying authoritative.

## [0.4.7] - 2026-10-05

### Added

- Added `MsgraphEvent::recurrence_id_of` (`ical` feature): the RECURRENCE-ID value the projection gives the occurrence of a series master that originally started at an instance's `originalStart`, so a consumer told an occurrence by its RECURRENCE-ID finds its Graph instance.
- Added `MsgraphMessage::change_key`, the version of the message that every edit moves.

### Changed

- `to_ical` and `to_ical_series` project an invitation Exchange took in by mail under the organizer's UID: its `iCalUId` is a global object id that wraps that UID (the `vCal-Uid` form), which is now unwrapped (`ical::original_uid`). A global object id Exchange minted itself, with no UID inside, stays as it is. A store keyed on the UID sees such events change UID once.

## [0.4.6] - 2026-10-04

### Added

- Added `MsgraphEvent::online_meeting` (`onlineMeeting.joinUrl`, read-only), selected by `MSGRAPH_EVENT_ICAL_SELECT`. `to_ical` mints the join link of an online meeting as `X-MICROSOFT-SKYPETEAMSMEETINGURL`, the property Outlook writes, so a Teams link reaches the iCalendar document; `from_ical` drops it.

## [0.4.5] - 2026-10-03

### Added

- Added `MsgraphPatternedRecurrence::bounds` (`ical` feature): the dates a series spans, following its range type. Graph fills the `endDate` of a `numbered` or `noEnd` range with `0001-01-01`, so reading `endDate` alone gave an instances window ending before it starts.

### Changed

- Documented that Graph returns `cancelledOccurrences` only on a read of a series master by id, never in a listing.

## [0.4.4] - 2026-10-02

### Fixed

- Fixed `update_from_ical` patching an event's body to `null`, which Graph refuses (HTTP 400, "The body of the item is invalid"): Graph reads back an empty HTML body, so any edit of an event without DESCRIPTION, or one clearing it, failed. A missing DESCRIPTION is now an empty text body, and bodies compare by their text.

## [0.4.3] - 2026-10-02

### Fixed

- Fixed `to_ical` writing an event in UTC: Graph answers a read in UTC, so a series created in Europe/Paris read back anchored on UTC and drifted by an hour at each DST change once expanded. `MSGRAPH_EVENT_ICAL_SELECT` now selects `originalStartTimeZone` and `originalEndTimeZone`, and the projection tells a UTC start and end in that zone when the database knows it.

- Fixed `from_ical` dropping an edited DESCRIPTION: a document read from Graph carries Exchange's HTML body as `X-ALT-DESC` beside the text, and the HTML always won, so `update_from_ical` saw no change and left the edit out of the patch. The HTML now wins only while it says what the text says.

- Documented that `to_ical_series` needs its exceptions read with `MSGRAPH_EVENT_ICAL_SELECT`: Graph's default instance listing leaves out `originalStart`, and an exception without it gets no RECURRENCE-ID.

## [0.4.2] - 2026-10-01

### Added

- Added the `ical` feature: `MsgraphEvent::to_ical`, `to_ical_series`, `from_ical`, `create_from_ical` and `update_from_ical` project an event, or a series with its exceptions, onto an iCalendar document and back.

  The recurrence maps onto an RRULE both ways, a rule Graph cannot hold being refused; cancelled occurrences become EXDATEs and exceptions VEVENTs with a RECURRENCE-ID. Windows zone names read as their CLDR IANA counterpart and every zone gets a VTIMEZONE, through ical-rs's `tzdb` feature. The UID and every unmanaged line ride a stash extended property, read back with `MSGRAPH_EVENT_STASH_EXPAND`. Only the series master is written back.

- Added `MsgraphEvent::cancelled_occurrences`.

- Added calendars and events: `calendars` (list, get, create, update, delete) and `events` (list, get, create, update, delete, the instances of a series, the calendar view and its delta), with `MsgraphCalendar`, `MsgraphEvent` and the recurrence, attendee and time types, and a client method each.

  An event's times keep the zone Graph returns, a Windows or an IANA name; the calendar view and its delta expand series within a window, the events listing returns series masters.

- Added `MsgraphContact::stashed_uid`, the vCard UID a contact's stash carries, for a sync engine to check that a write kept it.

### Changed

- The vCard UID rides the stash, so a contact keeps the UID it was written with. **Behaviour change.**

  It used to be dropped on write and minted from the Graph id on read, which gave one person two identities across a sync. A contact with no stashed UID, created by Graph itself or by an earlier version, still reads back with one minted from its Graph id.

## [0.4.1] - 2026-10-01

### Added

- Added the `vcard` feature: `MsgraphContact::to_vcard`, `from_vcard`, `create_from_vcard` and `update_from_vcard` project a Graph contact onto a vCard 4.0 document and back.

  Graph-only fields ride as read-only `X-MSGRAPH-*` properties, every other line round-trips through a stash extended property read back with `MSGRAPH_CONTACT_STASH_EXPAND`. The projection moved here from Cardamum, stash id included, so contacts Cardamum already stashed still read back.

## [0.4.0] - 2026-09-29

### Added

- Added `MsgraphClientStdConnectOptions::proxy`, tunnelling the connection through a SOCKS5 or HTTP proxy.

## [0.3.1] - 2026-09-29

### Added

- Added JSON batching (`POST /$batch`) and the matching `batch` client method.

### Removed

- Removed the thiserror dependency. Error messages, sources and `From` conversions are unchanged.

## [0.3.0] - 2026-08-15

### Added

- Added `MsgraphContactsDelta::from_link` and the matching `contacts_delta_from_link` client method, resuming a contacts delta round from a saved link.

### Changed

- Bumped pimalaya-stream to 0.3. **Behaviour change.**

  The transport now retries a stream reporting it is not ready for up to a minute, then fails with `TimedOut`, and a read deadline stops a silent server from blocking forever. Consumers must move to the same `Tls` type.

- Bumped io-http to 0.5.
- Raised the MSRV from 1.87 to 1.88.

## [0.2.2] - 2026-08-06

### Added

- Added the messages delta operation (`v1::rest::users::messages::delta`) and the matching `messages_delta` and `messages_delta_from_link` client methods.

## [0.2.1] - 2026-07-25

### Added

- Added the `schemars` feature, deriving `JsonSchema` on the mail output types. It is off by default and stays `no_std`.

## [0.2.0] - 2026-07-16

### Changed

- Moved each resource type into its resource module, dropping the internal `types` submodules.

  Entity types keep their path. `MsgraphField` moved to `v1::field`, and operation companions (`Msgraph*ListResponse`, the contacts delta types) moved into their operation module.

## [0.1.0] - 2026-07-15

### Added

- Added the I/O-free coroutine core for Microsoft Graph v1.0: the `MsgraphCoroutine` contract, the `MsgraphSend` HTTP/JSON primitive and the OData query serializer.
- Added the mail surface: mail folders, messages, attachments and the sendMail action.
- Added the contacts surface: contact folders and contacts, with delta.
- Added `MsgraphClientStd` (`client` feature), a std blocking client with a `connect` constructor behind the TLS features.

[unreleased]: https://github.com/pimalaya/io-msgraph/compare/v0.11.1..HEAD
[0.11.1]: https://github.com/pimalaya/io-msgraph/compare/v0.11.0..v0.11.1
[0.11.0]: https://github.com/pimalaya/io-msgraph/compare/v0.10.0..v0.11.0
[0.10.0]: https://github.com/pimalaya/io-msgraph/compare/v0.9.4..v0.10.0
[0.9.4]: https://github.com/pimalaya/io-msgraph/compare/v0.9.3..v0.9.4
[0.9.3]: https://github.com/pimalaya/io-msgraph/compare/v0.9.2..v0.9.3
[0.9.2]: https://github.com/pimalaya/io-msgraph/compare/v0.9.1..v0.9.2
[0.9.1]: https://github.com/pimalaya/io-msgraph/compare/v0.9.0..v0.9.1
[0.9.0]: https://github.com/pimalaya/io-msgraph/compare/v0.8.0..v0.9.0
[0.8.0]: https://github.com/pimalaya/io-msgraph/compare/v0.7.1..v0.8.0
[0.7.1]: https://github.com/pimalaya/io-msgraph/compare/v0.7.0..v0.7.1
[0.7.0]: https://github.com/pimalaya/io-msgraph/compare/v0.6.0..v0.7.0
[0.6.0]: https://github.com/pimalaya/io-msgraph/compare/v0.5.0..v0.6.0
[0.5.0]: https://github.com/pimalaya/io-msgraph/compare/v0.4.7..v0.5.0
[0.4.7]: https://github.com/pimalaya/io-msgraph/compare/v0.4.6..v0.4.7
[0.4.6]: https://github.com/pimalaya/io-msgraph/compare/v0.4.5..v0.4.6
[0.4.5]: https://github.com/pimalaya/io-msgraph/compare/v0.4.4..v0.4.5
[0.4.4]: https://github.com/pimalaya/io-msgraph/compare/v0.4.3..v0.4.4
[0.4.3]: https://github.com/pimalaya/io-msgraph/compare/v0.4.2..v0.4.3
[0.4.2]: https://github.com/pimalaya/io-msgraph/compare/v0.4.1..v0.4.2
[0.4.1]: https://github.com/pimalaya/io-msgraph/compare/v0.4.0..v0.4.1
[0.4.0]: https://github.com/pimalaya/io-msgraph/compare/v0.3.1..v0.4.0
[0.3.1]: https://github.com/pimalaya/io-msgraph/compare/v0.3.0..v0.3.1
[0.3.0]: https://github.com/pimalaya/io-msgraph/compare/v0.2.2..v0.3.0
[0.2.2]: https://github.com/pimalaya/io-msgraph/compare/v0.2.1..v0.2.2
[0.2.1]: https://github.com/pimalaya/io-msgraph/compare/v0.2.0..v0.2.1
[0.2.0]: https://github.com/pimalaya/io-msgraph/compare/v0.1.0..v0.2.0
[0.1.0]: https://github.com/pimalaya/io-msgraph/compare/root..v0.1.0
