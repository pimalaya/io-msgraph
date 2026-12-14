---
cairn: change
id: two-level-tests
status: active
created: 2026-12-14
---

# Two levels of tests

## Why

GUIDELINES tests-002 and the owner rulings 1 to 9 of 2026-12-14 (io-free cairn/changes/family-two-level-tests): unit tests in src/ drive a coroutine by hand with no network, integration tests in tests/ run the public API against real implementations (here the Microsoft test account), a test installing a process-global instrument stays in tests/ alone in its binary, and production files hold no test code. This revision applies the correction of the same day: a helper that resumes a `Pump` in the test and answers each yield in process is a hand driver, only a module mounted in an `app!`/`app_async!` catalogue (or a peer on a socket) is a fake.

The first version of the same day counted 190 tests in tests/ as D 35, U 107, C 34, L 14 (13 live plus one to add), P 0, B 0, K 0. Four of its nine questions are answered (see "Answered by the rulings").

spec/testing.md still says every public-API test lives in tests/ over the scripted host, the layer host and the canned net module: it moves with this change (delta in tasks).

## Helpers in tests/

- tests/scripted/mod.rs, 157 lines: `script` (lines 48-96) builds `Pump::<Http, _, _>::new(coroutine, ReadBufferNone::default())`, loops on `pump.resume()`, answers each `PumpState::Yielded { request, answer }` with the next canned `HttpOutput` of the same kind through `answer.reply(reply)` (a `RedirectDecide` with no scripted decision gets the proposed one), keeps every `HttpYield` in `Run::asked`, then asserts every reply was asked; `Run::requests`, `Run::wire` and `wire` render a request with `to_http_11_vec`; `send`, `ok`, `send_with`, `fail`, `response` build replies. No socket, no catalogue: HAND DRIVER. Used by 6 tests of tests/coroutines.rs.
- tests/common/mod.rs, 109 lines, mixed:
  - `refused` (lines 60-69, 10 lines): `Pump::<Http, _, _>::new`, one `resume`, returns the output on `PumpState::Complete` and panics on a yield: HAND DRIVER. Used by 7 tests of tests/coroutines.rs (5 alone, 2 beside `run`).
  - `IO` (line 25), the `Io<Http>` token every coroutine is built with: neither.
  - `blocking` (lines 27-32, `io_free::app! { net: crate::common::net; }`), `futures` (lines 34-39, `io_free::app_async! { net: crate::common::net; }`) and `run` (lines 41-58: `blocking::App::new(&())`, `app.modules.net.responses.push_back(response)`, `app.run(|io| ... http_layer(io, inner, &mut layer))`, returns `app.modules.net.written`): the catalogues mount the canned net module, `run` drives the coroutine inside io-http's real layer over it: FAKE.
  - `json_response`, `text_response`, `empty_response`, `http_response` (lines 71-109, 39 lines): raw HTTP/1.1 bytes handed to the canned net module's reads: part of the FAKE.
- tests/common/net.rs, 93 lines: `NetCanned` with `impl app::Module<'_>`, `impl<V: NetIo> Serve<Net, V>`, `impl<V: NetIo> ServeAsync<Net, V>`, `pub type Module<'a> = NetCanned` and `pub type Slot = NetSlot`; answers every `NetYield::Connect` with `Handle(n)`, `TlsUpgrade` with `Ok`, keeps every `Write`, hands each `Read` the next canned response, the end of stream once none is left. Stands in for the network inside the catalogues: FAKE. Used by 66 tests (tests/client.rs 7, tests/coroutines.rs 56, tests/logs.rs 3).
- tests/folding/mod.rs, 48 lines: `sample`, `folded`, `unfolded`, pure value helpers of the projection tests (a copy of the `tests` module of src/v1/rest/users/contacts.rs): neither driver nor fake. Used by tests/contacts_vcard.rs, tests/events_ical.rs, tests/todo_ical.rs.

## Counts

| Cat | client | coroutines | logs | resources | contacts_vcard | events_ical | todo_ical | msgraph | Total |
|---|---|---|---|---|---|---|---|---|---|
| D | 4 | 30 | 0 | 1 | 0 | 0 | 0 | 0 | 35 |
| U | 3 | 12 | 0 | 10 | 22 | 47 | 12 | 0 | 106 |
| H | 0 | 11 | 0 | 0 | 0 | 0 | 0 | 0 | 11 |
| F | 2 | 20 | 0 | 0 | 0 | 0 | 0 | 0 | 22 |
| C | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| O | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| P | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| G | 0 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 3 |
| I | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 13 | 13 |
| K | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Total | 9 | 73 | 3 | 11 | 22 | 47 | 12 | 13 | 190 |

The letter is the destination; the Via column of each table says how the test runs today. 66 rows run through a fake today (`NetCanned` in the `blocking` or `futures` catalogue, or through `run`): tests/client.rs 7, tests/coroutines.rs 56, tests/logs.rs 3; by letter D 34, U 7, F 22, G 3. 13 rows run against the Microsoft account, 11 through a hand driver alone (`script` 6, `refused` 5; 2 more F rows mix `refused` with `run` and are counted with the fake), the 100 others on nothing (pure functions and serde).

src/ holds 16 pure unit tests, no row: src/v1/rest/users/events/ical.rs 9, src/v1/rest/users/todo/tasks/ical.rs 3, src/v1/rest/users/contacts/vcard.rs 2, src/v1/rest/users/events/ical/windows_zones.rs 2.

First version, for the record: D 35, U 107, C 34, P 0, L 14, B 0, K 0 (190 tests). Its 34 C became H 10, F 21 and G 3; its U `rejects_a_link_off_the_graph_origin` became H; its L `a_command_runs_on_an_async_catalogue` became F (an integration gap); its 13 other L became I.

A row whose substance is a crate mapping or decision is U even when it runs through the fake today (the fake is in Via and goes); F is kept for the 22 rows whose substance is the exchange itself (the request a coroutine asks, how it reads the answer). No C: every test needing a coroutine by hand goes through the canned net module today, so it is F. No P: the one failure policy io-msgraph states, which request is safe to repeat, is already the pure `MsgraphApiError::is_retryable`; the reopen on a lost connection is io-http's layer. No O (a library).

## Integration tests today

tests/msgraph.rs, 13 tests, all `#[ignore = "requires Graph credentials and --ignored"]`, against the Microsoft test account: app-only on the Pimalaya test mailbox `microsoft@pimalaya.onmicrosoft.com` (`MSGRAPH_USER_ID` overrides it), a token minted in the test through the client credentials grant from `MSGRAPH_TENANT_ID`, `MSGRAPH_CLIENT_ID`, `MSGRAPH_CLIENT_SECRET` (or a hand-minted `MSGRAPH_ACCESS_TOKEN`, then `me`). They run on a blocking `io_free::app! { net: io_net_std; env: io_env_std; }` catalogue, never on `app_async!`. CI: the `msgraph-tests` job of .github/workflows/tests.yml, on pushes to pimalaya/io-msgraph only (a fork holds no secret), `nix develop -c cargo test --features ical,vcard --test msgraph -- --ignored --test-threads 1`, secrets `MICROSOFT_TENANT_ID`, `MICROSOFT_CLIENT_ID`, `MICROSOFT_CLIENT_SECRET`. Every resource a run creates is named `io-msgraph-test-<millis>` and removed by `with_cleanup` with the permanent deletes, whose failures only print a leftover warning.

| Test | What it covers |
|---|---|
| `account` | `msgraph_user_get`, `msgraph_mail_folder_list`, `msgraph_calendar_list` (default calendar), `msgraph_contact_folder_list` |
| `mail` | mail folders get, update, nest (create, move), copy, child list; messages create, get, get raw, update `isRead`, attachments create, list, get raw, delete, create MIME, copy, move, list (`top`), delete; delta round and delta link; the 404 envelope alone and inside `msgraph_batch`, `is_retryable` false on 404; send three ways (draft, JSON, MIME) with delivery awaited |
| `contacts` | contact folders create, get, update, list, child list; contacts create (email addresses), get, update, list (`top`), delete; delta round and delta link |
| `calendars` | calendar create, get, update, list; single event create, get, update, delete; events list and next links, calendar view; recurring event with an exception and a cancelled occurrence (`$select=cancelledOccurrences,recurrence`); event delta round and delta link |
| `ical` (ical) | an event round-tripped through `from_ical`, `create_from_ical`, `update_from_ical`, `to_ical` with the stash expand |
| `ical_series` (ical) | a series master written and read back through the projection |
| `ical_instances` (ical) | single occurrences of a series written through `msgraph_event_instance_list` and `instance_update_from_ical` |
| `ical_series_with_its_instances` (ical) | one series document with an EXDATE and an override, `MsgraphEventSeries` written through the instances |
| `ical_instance_windows` (ical) | ten years read in windows Graph accepts, next links through `MsgraphSession::run` and `msgraph_page_get`, the 400 on ten years at once |
| `ical_shapes` (ical) | the event shapes (all day, zones, durations) through the projection |
| `todo` | To Do lists create, get, update, list (and from link), delta, delete; tasks create, get (`$expand=checklistItems`), update, list, delta with a removal row, delete; checklist items list |
| `ical_todo` (ical) | a task round-tripped through the VTODO projection with the stash expand |
| `vcard` (vcard) | a contact round-tripped through the vCard projection with the stash expand |

## Classification

Paths in the Target column are under src/v1/rest/users/ unless they start with src/. "By hand" means the hand driver of tests/scripted/mod.rs (`script`) or tests/common/mod.rs (`refused`), wherever Q6 puts it.

### tests/client.rs

Every test but two runs the commands of `MsgraphRun`/`MsgraphRunAsync` on the `blocking` or `futures` catalogue over `NetCanned` (the fake); `session_debug_hides_its_credential` and `no_error_message_repeats_its_source` use no helper.

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `a_command_addresses_the_mailbox_owner_with_the_credential` | D | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `blocking` (`app!`) | every live command addresses the session's mailbox with its Bearer credential | delete; tests/msgraph.rs `account` (app-only, users/{DEFAULT_USER}) |
| `commands_lent_one_session_share_its_connection` | D | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `blocking` (`app!`) | connection reuse is io-http's layer, the session only lends it | delete; io-http tests/layer.rs `send_reuses_the_connection_of_its_origin` (or its replacement after io-http's own change) |
| `a_command_connects_with_the_session_profile` | F | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `blocking` (`app!`) | `MsgraphSession::run` stamps its profile on every request; through `NetCanned` | rewrite by hand: `MsgraphSession::run` over the Net vocabulary (`Pump::<Net, _, _>`), the first `NetYield::Connect` carries `NetProfile(3)` |
| `a_page_link_is_followed_through_the_session` | D | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `blocking` (`app!`) | live follows next links with `msgraph_page_get` through `run`; the `Prefer` header stays pinned by `a_listing_follows_its_next_link` | delete; tests/msgraph.rs `ical_instance_windows` |
| `a_refused_argument_opens_nothing` | D | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `blocking` (`app!`) | `run` forwards only what its coroutine asks; the refusal is pinned at the coroutine | delete; `rejects_a_user_id_url_resolution_drops` (H) |
| `a_command_runs_on_an_async_catalogue` | F | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `futures` (`app_async!`) | `MsgraphRunAsync` on the `futures` catalogue over `NetCanned`; no live test runs it | integration on the Microsoft account: a live async `account` on `app_async!` over io-net-std (gap 7), then delete |
| `async_commands_are_send` | U | fake: tests/common/net.rs `NetCanned`, in tests/common/mod.rs `futures` (`app_async!`) | compile-time `Send` check, nothing polled, but naming the futures needs a concrete async catalogue (today `futures` over `NetCanned`) | src/v1/client.rs tests, or folded into the live async test (Q5) |
| `session_debug_hides_its_credential` | U | - | `Debug` of `MsgraphSession` | src/v1/client.rs |
| `no_error_message_repeats_its_source` | U | - | `Display` and `source` of `MsgraphSendError` | src/v1/send.rs |

### tests/coroutines.rs

Helpers: `run` over `NetCanned` (fake, 56 tests), `refused` (hand driver, tests/common/mod.rs lines 60-69, 10 lines, 7 tests), `script` (hand driver, tests/scripted/mod.rs, 157 lines, 6 tests), none (6 tests). The F rows go through `run`; `rejects_an_attachment_over_what_one_request_takes` and `a_listing_follows_its_next_link` mix `run` and `refused`.

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `gets_user` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live reads the user with the credential | delete; tests/msgraph.rs `account` |
| `mail_folder_list_parses_value` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live lists mail folders | delete; tests/msgraph.rs `account` |
| `batch_posts_requests_and_parses_responses` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live batches a success and an inner 404 | delete; tests/msgraph.rs `mail` (`errors_and_batch`) |
| `batch_response_decodes_base64_bodies_and_retry_after` | U | - | pure serde and `MsgraphBatchResponse::bytes`, `retry_after`, no helper | src/v1/rest/batch.rs |
| `batch_rejects_empty_oversized_and_duplicate_ids` | H | hand driver: tests/common/mod.rs `refused` (10 lines) | refusal before any request | `refused`: `msgraph_batch` with 0, 21 and duplicate ids completes at its first resume with `InvalidRequest` |
| `creates_folder_posts_display_name` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live creates a folder and reads its name | delete; tests/msgraph.rs `mail` |
| `rejects_empty_folder_name` | H | hand driver: tests/common/mod.rs `refused` (10 lines) | refusal before any request | `refused`: `msgraph_mail_folder_create` with a blank name completes at its first resume |
| `rejects_a_user_id_url_resolution_drops` | H | hand driver: tests/common/mod.rs `refused` (10 lines) | the coroutines route the user id through `user_path` | `refused`: `msgraph_user_get`, `msgraph_mail_folder_delete` with "", ".", ".." complete at their first resume |
| `a_token_holding_a_line_break_never_reaches_the_wire` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | through io-http's layer over `NetCanned`; the layer refuses the header before any write, the mapping to `InvalidRequest` is pinned by hand | delete; io-http tests/layer.rs `invalid_request_opens_no_connection`, `a_request_the_host_cannot_serialise_is_invalid` (H, which takes the "no `X-Injected` in the message" assertion) |
| `deletes_folder_issues_delete` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the soft folder delete is never run live (gap 2) | rewrite by hand: `msgraph_mail_folder_delete`, one `Send` asked `DELETE /v1.0/me/mailFolders/AAA`, answered 204 |
| `permanent_delete_posts_an_empty_object` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live permanent deletes are in cleanups that never fail (gap 1, Q4) | rewrite by hand: `msgraph_mail_folder_permanent_delete`, one `Send` asked `POST .../permanentDelete` with body `{}` and `Content-Type: application/json`, answered 204 |
| `message_list_builds_odata_query` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live lists with `top` and a filter only | rewrite by hand: `msgraph_message_list`, the query of the one `Send` asked, unset params absent |
| `message_list_expands_an_extended_property` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live message list expands (gap 5) | rewrite by hand: `msgraph_message_list`, `$expand` asked, the properties parsed from the 200 |
| `message_list_selects_internet_message_headers` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live read of the headers, a null collection reads empty (gap 5) | rewrite by hand: `msgraph_message_list`, `$select` asked, headers parsed |
| `message_delta_parses_changes_and_removals` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live message removal row (gap 3) | rewrite by hand: `msgraph_message_delta`, a 200 with a change, a removal and a next link |
| `message_delta_from_link_closes_round_with_delta_link` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live follows a round to its delta link | delete; tests/msgraph.rs `mail` (`message_delta`) |
| `message_delta_builds_folder_scoped_url_with_select` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live never selects | rewrite by hand: `msgraph_message_delta_with_params`, folder path and `$select` asked |
| `message_delta_addresses_explicit_user` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live runs app-only on users/{id} | delete; tests/msgraph.rs `mail` |
| `message_delta_prefers_page_size_on_first_and_next_requests` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live page size (gap 4) | rewrite by hand: `msgraph_message_delta_with_params`, `msgraph_message_delta_from_link`, `Prefer: odata.maxpagesize` on each `Send` |
| `message_delta_takes_the_page_size_last` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live page size | rewrite by hand: `msgraph_message_delta_with_params`, the last page size asked |
| `message_delta_prefers_nothing_unless_asked` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | header absence | rewrite by hand: `msgraph_message_delta`, no `Prefer` on the `Send` |
| `contact_and_event_delta_prefer_page_size_when_asked` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live page size | rewrite by hand: `msgraph_contact_delta`, `msgraph_event_delta`, `Prefer` asked |
| `updates_message_patches_is_read` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live patches `isRead` and reads it back | delete; tests/msgraph.rs `mail` |
| `move_posts_destination_id` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live moves a message out and back | delete; tests/msgraph.rs `mail` |
| `message_get_selects_and_expands_only_when_asked` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live gets with neither option (gap 5) | rewrite by hand: `msgraph_message_get`, the query asked or absent |
| `message_get_raw_returns_mime_bytes` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live reads the MIME | delete; tests/msgraph.rs `mail` |
| `send_mail_mime_base64_encodes_body` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live sends MIME and awaits delivery | delete; tests/msgraph.rs `mail` (`send`) |
| `api_error_envelope_is_surfaced` | U | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the envelope parse; through `run` today | src/v1/send.rs `MsgraphApiError::of` |
| `an_api_error_carries_what_its_headers_ask` | U | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | `Retry-After`, `request-id`, `WWW-Authenticate` read from the response; through `run` today | src/v1/send.rs `MsgraphApiError::of`, `is_throttled`, `is_retryable` |
| `a_response_carries_its_headers` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the output keeps the response headers | rewrite by hand: `msgraph_send` through `msgraph_mail_folder_list`, a 200 carrying `Preference-Applied`, found in the output's headers |
| `parse_api_error_falls_back_on_missing_message_and_non_json` | U | - | already pure, no helper | src/v1/send.rs `parse_api_error` |
| `updates_folder_patches_display_name` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live renames a folder | delete; tests/msgraph.rs `mail` (`mail_folders`) |
| `create_mime_base64_encodes_to_messages` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live imports a MIME message | delete; tests/msgraph.rs `mail` |
| `lists_message_attachments` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live lists the attachment it created | delete; tests/msgraph.rs `mail` |
| `attachment_get_raw_returns_bytes` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live reads the bytes back | delete; tests/msgraph.rs `mail` |
| `deletes_attachment_issues_delete` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live deletes the attachment | delete; tests/msgraph.rs `mail` |
| `contact_folder_list_parses_value` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live lists contact folders | delete; tests/msgraph.rs `account`, `contacts` |
| `creates_contact_folder_posts_display_name` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live creates a contact folder | delete; tests/msgraph.rs `contacts` |
| `rejects_empty_contact_folder_name` | H | hand driver: tests/common/mod.rs `refused` (10 lines) | refusal before any request | `refused`: `msgraph_contact_folder_create` with a blank name completes at its first resume |
| `deletes_contact_folder_issues_delete` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the soft contact folder delete is never run live (gap 2) | rewrite by hand: `msgraph_contact_folder_delete`, one `DELETE` asked, answered 204 |
| `contact_list_builds_odata_query` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live lists with `top` only | rewrite by hand: `msgraph_contact_list`, the query asked |
| `contact_delta_parses_changes_and_removals` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live contact removal row nor select (gap 3) | rewrite by hand: `msgraph_contact_delta`, a 200 with a change and a removal |
| `contact_delta_from_link_requests_it_verbatim` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live follows its delta link | delete; tests/msgraph.rs `contacts` |
| `creates_contact_posts_email_addresses` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live creates a contact with email addresses and reads them back | delete; tests/msgraph.rs `contacts` |
| `updates_contact_patches_given_name` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live updates a contact | delete; tests/msgraph.rs `contacts` |
| `deletes_contact_issues_delete` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live deletes a contact | delete; tests/msgraph.rs `contacts` |
| `query_pairs_rename_to_odata_options` | U | - | serde renames, no helper | mail_folders/list.rs `MsgraphMailFolderListParams` |
| `calendar_list_parses_value` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live finds the default calendar | delete; tests/msgraph.rs `account` |
| `event_get_parses_a_series_master` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live reads series masters with their recurrence | delete; tests/msgraph.rs `calendars`, `ical_series` |
| `event_create_posts_into_the_named_calendar` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live creates into its calendar | delete; tests/msgraph.rs `calendars` |
| `event_update_patches_only_what_is_set_or_cleared` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the tri-state body and the live update | delete; tests/resources.rs `null_fields_serialize_as_explicit_null` (U), tests/msgraph.rs `calendars` |
| `a_series_reaches_its_instances_through_the_coroutines` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the same flow runs live | delete; tests/msgraph.rs `ical_series_with_its_instances`, tests/events_ical.rs `a_series_carries_its_exdate_and_override_to_their_instances` (U) |
| `event_instance_list_and_calendar_view_carry_their_window` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live reads instances and the calendar view in windows | delete; tests/msgraph.rs `ical_instance_windows`, `calendars` |
| `event_delta_parses_changes_and_removals` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | no live event removal row (gap 3) | rewrite by hand: `msgraph_event_delta`, a 200 with a change and a removal |
| `todo_list_list_reads_the_built_in_lists` | U | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | an unknown well-known name reads as `UnknownFutureValue`; the request runs live; through `run` today | todo/lists.rs `MsgraphTodoWellknownListName` serde |
| `todo_task_get_expands_into_its_list` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live gets a task with `$expand=checklistItems` | delete; tests/msgraph.rs `todo` |
| `todo_task_writes_post_and_patch_into_the_list` | D | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live creates and updates tasks | delete; tests/msgraph.rs `todo` |
| `todo_task_delta_parses_changes_and_removals` | F | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | live reads a removal row, but never a page size | rewrite by hand: `msgraph_todo_task_delta`, `Prefer` asked, a change and a removal parsed |
| `rejects_an_attachment_over_what_one_request_takes` | F | fake: tests/common/net.rs `NetCanned`, through `run`; hand driver: tests/common/mod.rs `refused` (10 lines) | refusal at the limit; the fitting half through `run` | rewrite by hand: `msgraph_attachment_create` at the limit asks one `Send` (`script`), one byte over completes at its first resume (`refused`) |
| `rejects_a_link_off_the_graph_origin` | H | hand driver: tests/common/mod.rs `refused` (10 lines) | the eight `*_from_link` coroutines refuse a link off the Graph origin through `link_url` | `refused`: `msgraph_message_delta_from_link`, `msgraph_contact_delta_from_link`, `msgraph_event_delta_from_link`, `msgraph_event_list_from_link`, `msgraph_todo_list_delta_from_link`, `msgraph_todo_list_list_from_link`, `msgraph_todo_task_delta_from_link`, `msgraph_todo_task_list_from_link` on four foreign links, each completes with `InvalidRequest` |
| `a_listing_follows_its_next_link` | F | fake: tests/common/net.rs `NetCanned`, through `run`; hand driver: tests/common/mod.rs `refused` (10 lines) | `Prefer`, count and refusals of a page; the following half through `run` | rewrite by hand: `msgraph_page_get` on the next link asks one `Send` with `Prefer: odata.maxpagesize=5`, the 200 parsed with its count (`script`); two foreign links complete at the first resume (`refused`) |
| `a_server_error_is_retryable_only_where_a_repeat_is_safe` | U | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the method decides; through `run` today | src/v1/send.rs `MsgraphApiError::is_retryable` |
| `a_cleared_recipient_list_reaches_the_patch` | U | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | serde of the tri-state lists; through `run` today | messages.rs `MsgraphMessage` |
| `http_send_error_is_none_for_a_refusal` | U | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | a refusal maps to `None`; through io-http's layer over `run` today | src/v1/send.rs `MsgraphSendError::http_send_error`, the refusal built as io-http's layer builds it |
| `a_path_segment_keeps_a_graph_id_and_encodes_separators` | U | - | already pure, no helper | src/v1/send.rs `path_segment`, `user_path` |
| `a_path_segment_refuses_what_url_resolution_drops` | U | - | already pure, no helper | src/v1/send.rs `path_segment`, `user_path` |
| `a_parameter_the_serializer_refuses_fails_the_call` | U | - | error mapping, no helper | src/v1/send.rs `From<HttpQuerySerializeError>` |
| `a_request_asks_one_send_with_the_default_bounds` | H | hand driver: tests/scripted/mod.rs `script` (157 lines) | already driven by hand | `script`: `msgraph_send`, one `Send` with the default body bound and profile, answered 200, wire checked |
| `a_redirect_fails_with_its_url_kept_out_of_the_message` | H | hand driver: tests/scripted/mod.rs `script` (157 lines) | already driven by hand | `script`: `msgraph_send`, one `Send` answered 302 with a credentialed `Location` |
| `a_redirect_without_a_location_reads_as_an_api_error` | H | hand driver: tests/scripted/mod.rs `script` (157 lines) | already driven by hand | `script`: `msgraph_send`, one `Send` answered 302 with no `Location` |
| `a_host_failure_is_a_send_error` | H | hand driver: tests/scripted/mod.rs `script` (157 lines) | already driven by hand | `script`: `msgraph_send`, one `Send` answered `HttpSendError::Net(NetError::Interrupted)` |
| `a_request_the_host_cannot_serialise_is_invalid` | H | hand driver: tests/scripted/mod.rs `script` (157 lines) | already driven by hand | `script`: `msgraph_send`, one `Send` answered `Http11SendError::InvalidRequest` |
| `a_raw_body_is_bounded_by_its_caller` | H | hand driver: tests/scripted/mod.rs `script` (157 lines) | already driven by hand | `script`: `msgraph_send_bytes`, one `Send` bounded at 7, no `Accept`, answered 200 |

### tests/logs.rs

The binary installs a capturing `log::set_logger` (`Capture` into the static `RECORDS`) at trace level: ruling 9 names it. Its three tests drive every coroutine through `run` (io-http's layer over `NetCanned` on the `blocking` catalogue), so they go through the fake today and must be rewritten to drive by hand. Driven by hand, only io-msgraph's records remain; the token and link query never reaching io-http's own records is io-http tests/log.rs `no_credential_in_logs` (Q6 of this file).

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `no_record_holds_the_token_or_a_link_query` | G | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the records of an exchange; through the fake today | stays alone in tests/logs.rs; rewrite by hand (`script`): `msgraph_message_delta_from_link`, `msgraph_page_get`, `msgraph_message_get`, each one `Send` answered 200 |
| `no_record_holds_the_token_of_a_link_graph_answered` | G | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | records and the `Debug` of a page; through the fake today | stays; rewrite by hand: `msgraph_message_delta_from_link`, `msgraph_page_get`, `msgraph_batch`, each one `Send` answered with a page or batch carrying links (the `Debug` part may become U in src/v1/page.rs) |
| `no_request_body_is_logged` | G | fake: tests/common/net.rs `NetCanned`, through tests/common/mod.rs `run` | the records of every write; through the fake today | stays; rewrite by hand: the 17 write coroutines and `msgraph_batch`, each one `Send` answered 200 (the `Debug` of `MsgraphBatchRequest` may become U in src/v1/rest/batch.rs) |

### tests/resources.rs

No helper: pure serde.

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `unset_fields_are_omitted` | U | - | serde | src/v1/field.rs `MsgraphField` |
| `null_fields_serialize_as_explicit_null` | U | - | serde | src/v1/field.rs `MsgraphField` |
| `set_fields_serialize_as_values_including_empty_collections` | U | - | serde | src/v1/field.rs `MsgraphField` |
| `deserialization_distinguishes_missing_from_null` | U | - | serde | src/v1/field.rs `MsgraphField` |
| `a_page_leaves_out_the_links_and_the_count_it_does_not_hold` | U | - | serde | src/v1/page.rs `MsgraphPage` |
| `a_calendar_reads_its_online_meeting_providers` | U | - | serde | calendars.rs `MsgraphCalendar` |
| `an_update_can_clear_the_categories` | U | - | serde | messages.rs `MsgraphMessage` |
| `an_event_reads_and_writes_back_its_online_meeting_provider` | U | - | serde | events.rs `MsgraphEvent` |
| `a_provider_this_version_does_not_know_reads_as_unknown` | U | - | serde | events.rs `MsgraphOnlineMeetingProviderType` |
| `an_event_left_without_provider_sends_none` | U | - | serde | events.rs `MsgraphEvent` |
| `a_counted_page_carries_its_count` | D | - | `MsgraphMessageListResponse` is `MsgraphPage<MsgraphMessage>` | delete; `a_page_leaves_out_the_links_and_the_count_it_does_not_hold` (U) |

### tests/contacts_vcard.rs

Pure projection tests over tests/folding/mod.rs: they move into the test module of contacts/vcard.rs, with `full_contact` and `stashing` (merged with the one there).

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `to_vcard_projects_every_mapped_field` | U | - | projection | `MsgraphContact::to_vcard` |
| `to_vcard_composes_fn_from_name_parts` | U | - | projection | `to_vcard` |
| `from_vcard_reads_managed_props` | U | - | projection | `from_vcard` |
| `from_vcard_clears_absent_managed_fields_and_keeps_unmanaged_unset` | U | - | projection | `from_vcard` |
| `update_from_vcard_keeps_only_changed_fields` | U | - | projection | `update_from_vcard` |
| `update_from_vcard_of_a_name_part_keeps_the_display_name` | U | - | projection | `update_from_vcard` |
| `update_from_vcard_clears_collections_with_empty_sets` | U | - | projection | `update_from_vcard` |
| `update_from_vcard_of_identical_cards_is_empty` | U | - | projection | `update_from_vcard` |
| `create_from_vcard_drops_nulls_and_empty_collections` | U | - | projection | `create_from_vcard` |
| `from_vcard_respects_graph_slots` | U | - | projection | `from_vcard` |
| `round_trip` | U | - | projection | `from_vcard`, `to_vcard` |
| `stash_preserves_unprojected_props` | U | - | projection | `from_vcard`, `to_vcard` |
| `minted_props_project_and_consume` | U | - | projection | `to_vcard`, `from_vcard` |
| `update_from_vcard_tracks_the_stash` | U | - | projection | `update_from_vcard` |
| `create_from_vcard_drops_the_empty_stash` | U | - | projection | `create_from_vcard` |
| `the_expand_clause_names_the_stash` | U | - | constants agree | `MSGRAPH_CONTACT_STASH_EXPAND` |
| `a_vcard_uid_rides_the_stash_and_wins_over_the_graph_id` | U | - | projection | `create_from_vcard`, `stashed_uid` |
| `a_folded_uid_reads_back_whole` | U | - | projection | `from_vcard`, `stashed_uid` |
| `a_stash_stored_folded_reads_back_whole` | U | - | projection | `stashed_uid`, `to_vcard` |
| `a_uid_holding_separators_is_answered_whole` | U | - | projection | `create_from_vcard`, `stashed_uid` |
| `a_name_suffix_rides_the_generation` | U | - | projection | `from_vcard`, `update_from_vcard` |
| `a_contact_graph_created_mints_its_uid_from_the_graph_id` | U | - | projection | `stashed_uid`, `to_vcard` |

### tests/events_ical.rs

Pure projection tests over tests/folding/mod.rs: they move into the test module of events/ical.rs, with their helpers (`master` merged with the one there, `weekly`, `windows`, `stashing`, `occurrence`, `series`, `moved`, `utc_read`, `html_read`, `without_description`).

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `a_stashed_alarm_reads_back_whole` | U | - | projection, near duplicate of src `a_stashed_alarm_keeps_its_folded_lines` (Q7) | `MsgraphEvent::from_ical`, `to_ical` |
| `a_windows_zoned_series_projects_with_its_rule_and_zone` | U | - | projection | `to_ical` |
| `an_exception_carries_the_series_uid_and_its_original_start` | U | - | projection | `to_ical_series` |
| `a_global_object_id_gives_back_the_uid_it_wraps` | U | - | pure | `original_uid` |
| `an_invitation_taken_in_by_mail_keeps_the_organizer_uid` | U | - | projection | `to_ical_series` |
| `an_occurrence_is_told_by_the_recurrence_id_the_projection_writes` | U | - | pure | `recurrence_id_of` |
| `an_all_day_event_projects_as_dates_and_back` | U | - | projection | `to_ical`, `from_ical` |
| `a_relative_monthly_rule_round_trips_through_its_index` | U | - | projection | `from_ical`, `to_ical` |
| `an_end_date_ends_at_midnight_in_the_series_zone` | U | - | projection | `to_ical` |
| `a_series_is_bounded_by_its_range_type_not_the_sentinel_end` | U | - | pure | `MsgraphPatternedRecurrence::bounds` |
| `a_bounded_series_inside_the_range_is_one_window` | U | - | pure | `instance_windows` |
| `a_series_over_five_years_is_cut_in_windows_graph_accepts` | U | - | pure | `instance_windows` |
| `an_open_ended_series_ends_where_the_range_does` | U | - | pure | `instance_windows` |
| `a_series_the_range_does_not_meet_has_no_window` | U | - | pure | `instance_windows` |
| `the_end_date_of_a_series_is_read_whole` | U | - | pure | `instance_windows` |
| `a_numbered_series_is_bounded_by_its_occurrences` | U | - | pure | `instance_windows` |
| `a_series_whose_bounds_do_not_read_has_no_windows` | U | - | pure | `instance_windows` |
| `what_graph_cannot_hold_is_refused_by_name` | U | - | projection | `from_ical` |
| `a_duration_gives_the_end` | U | - | projection | `from_ical` |
| `the_uid_and_the_remainder_ride_the_stash` | U | - | projection | `create_from_ical`, `stashed_uid` |
| `a_fold_inside_a_character_is_stashed_whole` | U | - | projection | `from_ical`, `to_ical` |
| `a_folded_uid_reads_back_whole` | U | - | projection | `from_ical`, `stashed_uid` |
| `a_stash_stored_folded_reads_back_whole` | U | - | projection | `stashed_uid`, `to_ical` |
| `a_weekday_that_is_not_ascii_is_refused` | U | - | projection | `from_ical` |
| `an_event_without_an_end_takes_the_one_its_start_implies` | U | - | projection | `from_ical` |
| `an_update_sends_only_what_changed` | U | - | projection | `update_from_ical` |
| `an_occurrence_moved_alone_sends_its_new_times` | U | - | projection | `instance_update_from_ical` |
| `a_reverted_occurrence_takes_the_series_fields_back` | U | - | projection | `instance_update_from_ical` |
| `an_occurrence_as_graph_holds_it_sends_nothing` | U | - | projection | `instance_update_from_ical` |
| `a_series_carries_its_exdate_and_override_to_their_instances` | U | - | projection | `MsgraphEventSeries::create_from_ical` |
| `an_occurrence_cancelled_twice_or_by_its_status_is_deleted` | U | - | projection | `MsgraphEventSeries::create_from_ical` |
| `an_update_writes_what_changed_of_the_instances` | U | - | projection | `MsgraphEventSeries::update_from_ical` |
| `a_dropped_override_takes_the_series_back` | U | - | projection | `MsgraphEventSeries::update_from_ical` |
| `an_update_moving_the_series_writes_its_instances_again` | U | - | projection | `MsgraphEventSeries::update_from_ical` |
| `an_override_moved_far_is_listed_where_it_stands` | U | - | projection | `MsgraphEventSeries::update_from_ical` |
| `what_graph_cannot_hold_of_a_series_is_named` | U | - | projection | `MsgraphEventSeries::create_from_ical`, `update_from_ical` |
| `a_change_picks_its_instance_from_a_listing` | U | - | pure | `MsgraphEventInstanceChange::is_instance` |
| `a_utc_read_is_told_in_its_original_zone` | U | - | projection | `to_ical` |
| `an_unknown_original_zone_stays_utc` | U | - | projection | `to_ical` |
| `an_all_day_read_keeps_its_dates` | U | - | projection | `to_ical` |
| `an_untouched_description_keeps_the_html` | U | - | projection | `from_ical` |
| `an_edited_description_beats_its_stale_html` | U | - | projection | `update_from_ical` |
| `an_empty_html_body_matches_a_document_without_description` | U | - | projection | `update_from_ical` |
| `a_cleared_description_sends_an_empty_text_body` | U | - | projection | `update_from_ical` |
| `an_event_without_description_is_created_with_no_body` | U | - | projection | `create_from_ical`, `MsgraphEventSeries::create_from_ical` |
| `an_event_with_description_is_created_with_its_body` | U | - | projection | `create_from_ical` |
| `the_expand_clause_names_the_stash` | U | - | constants agree | `MSGRAPH_EVENT_STASH_EXPAND` |

### tests/todo_ical.rs

Pure projection tests over tests/folding/mod.rs: they move into the test module of todo/tasks/ical.rs, whose `graph_task`, `lines`, `stored` and `stashing` they share.

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `a_graph_task_reads_as_one_vtodo` | U | - | projection | `MsgraphTodoTask::to_ical` |
| `a_due_date_is_the_nearest_midnight_in_the_callers_zone` | U | - | projection | `to_ical` |
| `a_written_task_reads_back_as_written` | U | - | projection | `create_from_ical`, `to_ical` |
| `coarse_lines_come_back_while_graph_agrees` | U | - | projection | `create_from_ical`, `to_ical` |
| `graph_only_states_ride_their_own_property` | U | - | projection | `from_ical`, `to_ical` |
| `an_update_sends_what_changed` | U | - | projection | `update_from_ical` |
| `a_recurrence_repeats_on_the_due_date` | U | - | projection | `from_ical`, `to_ical` |
| `an_absolute_alarm_is_the_reminder_and_others_survive_whole` | U | - | projection | `from_ical`, `to_ical` |
| `a_folded_uid_and_a_folded_written_form_read_back_whole` | U | - | projection | `from_ical`, `stashed_uid` |
| `a_stash_stored_folded_reads_back_whole` | U | - | projection | `stashed_uid`, `to_ical` |
| `a_weekday_that_is_not_ascii_is_refused` | U | - | projection | `from_ical` |
| `a_document_without_a_task_is_refused` | U | - | projection | `from_ical` |

### tests/msgraph.rs

| Test | Cat | Via | Reason | Target |
|---|---|---|---|---|
| `account`, `mail`, `contacts`, `calendars`, `todo` | I | account: Microsoft | Microsoft test account (table above) | stays |
| `ical`, `ical_series`, `ical_instances`, `ical_series_with_its_instances`, `ical_instance_windows`, `ical_shapes`, `ical_todo` (feature ical) | I | account: Microsoft | Microsoft test account | stays |
| `vcard` (feature vcard) | I | account: Microsoft | Microsoft test account | stays |

## Test-only code in production files

Checked: `#[cfg(test)]` and `cfg(all(test, ...))` outside the test module closing a file, `#[doc(hidden)]` (none), `#[allow(dead_code)]` (none), test-only constructors, constants, variants and trait defaults (none found), `pub` items only tests use (`parse_api_error`, `path_segment`, `user_path`, `original_uid`, `instance_windows`, `is_instance`, `recurrence_id_of`, `stashed_uid` are public API the crate documents, `link_url` is `pub(crate)` and used by eight coroutines). The `#[cfg(test)]` at src/v1/rest/users/events/ical.rs line 2468, src/v1/rest/users/todo/tasks/ical.rs line 1012, src/v1/rest/users/contacts/vcard.rs line 960 and src/v1/rest/users/events/ical/windows_zones.rs line 161 are the test modules closing those files.

| File | Lines | Count | What | Removing it needs |
|---|---|---|---|---|
| src/v1/rest/users/contacts.rs | 217-262 | 46 | `#[cfg(all(test, any(feature = "ical", feature = "vcard")))] pub(crate) mod tests`: the fold helpers `sample`, `folded`, `unfolded`, no test of its own, a test module of contacts.rs shared through `crate::...::contacts::tests::*` by the test modules of contacts/vcard.rs, events/ical.rs and todo/tasks/ical.rs | copy the three helpers (about 40 lines) into each of the three test modules and delete the module, or keep it as ruled (Q2); the 81 projection U tests moving from tests/ use the same helpers |

## Fakes in tests/

| File | Lines | Count | Used by | What replaces it |
|---|---|---|---|---|
| tests/common/net.rs | 1-93 | 93 | `NetCanned`, mounted by the catalogues of tests/common/mod.rs: tests/client.rs 7, tests/coroutines.rs 56, tests/logs.rs 3 | the hand driver (`script`) for the F and G rows, pure unit tests for the U rows, the covering live or io-http tests for the D rows, a live async test for `a_command_runs_on_an_async_catalogue` |
| tests/common/mod.rs | 9, 27-58, 71-109 | 72 | `mod net`, the `blocking` (`app!`) and `futures` (`app_async!`) catalogues over `NetCanned`, `run` (io-http's layer over the catalogue), the raw response builders | the same; `IO` (line 25) and `refused` (lines 60-69) are not fake and go wherever Q6 puts the hand drivers |

165 lines of fake in all. tests/scripted/mod.rs (157 lines) and `refused` (10 lines) are hand drivers, not fakes: their place is Q6. tests/folding/mod.rs (48 lines) goes with the projection tests moving into src/, which use the src/ copy (or their own copies, Q2).

## Integration gaps

Each on the Microsoft test account, in tests/msgraph.rs, run by the existing `msgraph-tests` job (no new secret).

1. Permanent deletes asserted: `msgraph_mail_folder_permanent_delete`, `msgraph_contact_folder_permanent_delete`, `msgraph_calendar_permanent_delete` and `msgraph_message_permanent_delete` run only in cleanups whose failures print a leftover and never fail the run. Assert one of each in a test body (the 204, then a 404 on a get).
2. Soft deletes `msgraph_mail_folder_delete`, `msgraph_contact_folder_delete`, `msgraph_calendar_delete` never run live, on purpose since 2026-11-19 (a run leaves nothing in Deleted Items, where Graph no longer lists the folders). See Q8.
3. Delta removal rows (`@removed`) for messages, contacts and events: only To Do tasks read one live. Each delta test deletes its item and waits for the removal on the delta link, as `todo` does.
4. Page size: `msgraph_message_delta_with_params` is never called live and no live request sends `Prefer: odata.maxpagesize` (message, contact, event delta, `msgraph_page_get`); assert the page holds at most the size asked and the `Preference-Applied` header the output keeps.
5. Message reads with options: `msgraph_message_list` and `msgraph_message_get` with `$select` and `$expand` of a single-value extended property, `internetMessageHeaders` read from a message created from MIME (and a null collection reading empty on a draft).
6. `msgraph_todo_task_list_from_link` is never called live: list tasks with `top: Some(1)` over two tasks and follow the next link.
7. `MsgraphRunAsync` never runs live: an async `account` on an `app_async!` catalogue over io-net-std, which needs an executor in the dev-dependencies (a `block_on` with a noop waker does not drive io-net-std's async module). It replaces `a_command_runs_on_an_async_catalogue` and may carry the `Send` check (Q5).
8. API error headers: the live 404 of `errors_and_batch` asserts the status and `is_retryable` only; assert `request_id` read from the `request-id` header.

## Questions for the owner

1. Q6 (family, open): the 11 H tests, and the 22 F and 3 G rewrites, drive by hand through `script` (tests/scripted/mod.rs, 157 lines) and `refused` (10 lines). Moving them to src/ (operation files, src/v1/send.rs, src/v1/page.rs, src/v1/rest/batch.rs, src/v1/client.rs) or keeping them in tests/ waits on Q6. Local point either way: `refused` joins `script` in one driver file when tests/common/ goes.
2. src/v1/rest/users/contacts.rs lines 217-262: a `#[cfg(test)]` module of one production file shared by three others. Is it a seam under tests-002 ("no `#[cfg(test)]` item outside the test modules")? Copy the three helpers into each of the three test modules (ruling 5's logic, about 120 lines in all), or keep the one module.
3. The 35 D lean on the live job, which runs only on pushes to pimalaya/io-msgraph with its secrets: a broken method, path or body of `msgraph_user_get`, the folder, message, attachment, contact, calendar and To Do writes would no longer fail `cargo test` locally or on a fork. Accept, or keep the 30 coroutine D of tests/coroutines.rs as hand-driver tests (cheap with `script`)?
4. `permanent_delete_posts_an_empty_object` (F): rewrite it by hand, or delete it as D once gap 1 asserts a permanent delete in a test body? The body `{}` and its type are what Graph refuses without (411, 400), which a fork would then not check (Q3).
5. `async_commands_are_send` (U): naming the futures needs a concrete async catalogue. In src/v1/client.rs tests that is an `app_async!` over io-net-std (a dev-dependency), built and never run; or the live async test of gap 7 asserts `Send` on its futures and this row becomes D. Which?
6. tests/logs.rs (G), driven by hand: only io-msgraph's records remain; the credential and link query never reaching io-http's records is left to io-http tests/log.rs `no_credential_in_logs`. Confirm, and confirm its three tests may share the one binary and the one logger.
7. tests/events_ical.rs `a_stashed_alarm_reads_back_whole` nearly duplicates src/v1/rest/users/events/ical.rs `a_stashed_alarm_keeps_its_folded_lines`: merge them when it moves (U kept), or D?
8. Gap 2: the soft deletes of folders and calendars stay off the live suite (the 2026-11-19 rule) and are covered by hand only, or a live soft delete is followed by a permanent delete of the item out of Deleted Items (possible for messages, not for folders Graph stops listing)?

## Answered by the rulings

- First version Q1 (hand driver home, a shared driver as a "scripted host"): the correction, `script` and `refused` are hand drivers, not fakes; their place is the family's Q6 (question 1 above).
- First version Q5 (a live async test or leave it to io-free): ruling 8, gaps are filled; listed as gap 7.
- First version Q7 (a capturing logger in the lib test binary): ruling 9, it stays in tests/ alone in its binary and drives by hand (G rows); what is left is question 6 above.
- First version Q8 (link routing pinned by one test per coroutine or `link_url` alone): the correction, `rejects_a_link_off_the_graph_origin` already drives the eight coroutines by hand (H) and stays whole.
