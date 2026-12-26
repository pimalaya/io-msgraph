---
cairn: tasks
change: two-level-tests
---

# Tasks

- [ ] Owner rulings: the family's Q6 (hand-driver tests in src/ or tests/) and the local questions 2 to 8 of proposal.md (contacts.rs helper module, D against the live-only job, permanent delete, `Send` check catalogue, logs through io-http's records, alarm near duplicate, soft deletes live)
- [x] Record the test count per binary before the work (all features): lib 16, tests/client.rs 9, tests/contacts_vcard.rs 22, tests/coroutines.rs 73, tests/events_ical.rs 47, tests/logs.rs 3, tests/msgraph.rs 13 (ignored), tests/resources.rs 11, tests/todo_ical.rs 12, doctests 1 (3 ignored); default features: lib 0, client 9, coroutines 72, logs 3, msgraph 5 (ignored), resources 11
- [x] delta.md: spec/testing.md requirement "Public-API tests live in tests/" REMOVED, "Tests on two levels" ADDED
- [x] Hand driver: `refused` moved from tests/common/mod.rs beside `script` in tests/scripted/mod.rs, with `exchange` (one reply, output and wire bytes), `json` and `raw` (reply builders); the hand-driver tests stay in tests/ until Q6
- [x] U (104 moved): the projection tests into the test modules of src/v1/rest/users/contacts/vcard.rs (22), src/v1/rest/users/events/ical.rs (46) and src/v1/rest/users/todo/tasks/ical.rs (12), their helpers merged with the ones there (duplicates `stashing`, `graph_task`, `lines`, `stored`, `PARIS`, `UNMANAGED`, `master` kept once); the serde tests into src/v1/field.rs (4), src/v1/page.rs (1), calendars.rs (1), messages.rs (2), events.rs (3), todo/lists.rs (1), mail_folders/list.rs (1), src/v1/rest/batch.rs (1); the error tests into src/v1/send.rs (9) and src/v1/client.rs (1), the 7 that ran through `NetCanned` rewritten on `MsgraphApiError::of`, `is_retryable`, `http_send_error` with the refusal built as io-http's layer builds it, the tri-state serde and the well-known list name serde
- [ ] U left: `a_stashed_alarm_reads_back_whole` stays alone in tests/events_ical.rs (Q7); `async_commands_are_send` stays on the `futures` catalogue (Q5)
- [x] F (20 of 22): the 19 of tests/coroutines.rs rewritten by hand on `exchange`, `script` and `refused`; `a_command_connects_with_the_session_profile` rewritten by hand over the Net vocabulary (`MsgraphSession::run` under `Pump::<Net, _, _>`, the first `NetYield::Connect` carries `NetProfile(3)`)
- [ ] F left: `permanent_delete_posts_an_empty_object` on the fake (Q4); `a_command_runs_on_an_async_catalogue` on the `futures` catalogue until gap 7 (no async net host serving `ServeAsync<Net, _>`)
- [x] H (11): left on `script`/`refused` in tests/coroutines.rs (Q6)
- [ ] G (3): tests/logs.rs stays alone in its binary, still on `run` over `NetCanned` (Q6 of proposal.md)
- [x] D (5 of 35): deleted after checking each cover (table below)
- [ ] D left (30): the coroutine D of tests/coroutines.rs stay on `run` over `NetCanned` (Q3)
- [x] Delete what left: tests/resources.rs, tests/contacts_vcard.rs, tests/todo_ical.rs, tests/folding/ and their `[[test]]` entries in Cargo.toml
- [ ] The fakes tests/common/net.rs and the `blocking`/`futures` catalogues and `run` of tests/common/mod.rs stay for the owner rows (Q3, Q4, Q5, Q6, gap 7)
- [ ] src/v1/rest/users/contacts.rs lines 217-262 kept as they are (Q2)
- [x] Inline-qualified macro paths: `io_free::app!`, `io_free::app_async!` and `io_free::run_traits!` replaced by `use` in src/lib.rs and src/v1/client.rs (doctests included), README.md, tests/common/mod.rs and tests/msgraph.rs
- [x] Gap 1: `mail_folders`, `contact_folders`, `calendar_metadata` and `errors_and_batch` permanently delete a throwaway item and assert the 404 that follows (compiled only)
- [ ] Gap 2: soft deletes (Q8)
- [x] Gap 3: `message_delta` and `contact_delta` delete their item and wait for the removal row; events left (no event delta step in the live suite yet)
- [x] Gap 4: the message and contact delta rounds ask pages of one (`max_page_size: Some(1)`) and assert the page size; Graph sends no `Preference-Applied` header on a message delta (CI run 49382703775, 2026-12-14), so only the page length is asserted; event delta and `msgraph_page_get` with a size left
- [x] Gap 5: `msgraph_message_get` with `$select` reads the `internetMessageHeaders` of the MIME import; `$expand` of a single-value extended property and the list with options left
- [x] Gap 6: `todo_crud` lists with `top: Some(1)` over two tasks and follows `msgraph_todo_task_list_from_link`
- [ ] Gap 7: live async `account` (blocked on the family's async net host)
- [x] Gap 8: `request_id` asserted on the live 404 of `errors_and_batch`
- [x] AGENTS.md and CONTRIBUTING.md test layout lines; src/lib.rs names no test layout
- [x] Gate: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings` and default features, `cargo test --all-features` and default features, `cargo build --no-default-features`, `cargo deny check`, cairn/verify.sh
- [x] Test counts per binary after (below)
- [x] Fold the delta into spec/testing.md, log cairn/log/2026-12-14-two-level-tests.md
- [ ] Archive (after the owner rows)

## D covers

| Deleted test | Covered by |
|---|---|
| tests/client.rs `a_command_addresses_the_mailbox_owner_with_the_credential` | tests/msgraph.rs `account` (app-only, users/{DEFAULT_USER}) |
| tests/client.rs `commands_lent_one_session_share_its_connection` | io-http src/layer.rs `take_idle_lends_the_connection_of_its_origin_only` and `keep_keeps_one_connection_per_origin_while_the_server_allows_it` (`send_reuses_the_connection_of_its_origin` is gone from io-http) |
| tests/client.rs `a_page_link_is_followed_through_the_session` | tests/msgraph.rs `ical_instance_windows`; `Prefer` on a next link pinned by tests/coroutines.rs `a_listing_follows_its_next_link` |
| tests/client.rs `a_refused_argument_opens_nothing` | tests/coroutines.rs `rejects_a_user_id_url_resolution_drops` (H) |
| tests/resources.rs `a_counted_page_carries_its_count` | src/v1/page.rs `a_page_leaves_out_the_links_and_the_count_it_does_not_hold` |

## Counts after

| Binary | All features before | All features after | Default before | Default after |
|---|---|---|---|---|
| lib (src/) | 16 | 120 | 0 | 24 |
| tests/client.rs | 9 | 3 | 9 | 3 |
| tests/coroutines.rs | 73 | 61 | 72 | 60 |
| tests/contacts_vcard.rs | 22 | gone | - | - |
| tests/events_ical.rs | 47 | 1 | - | - |
| tests/todo_ical.rs | 12 | gone | - | - |
| tests/resources.rs | 11 | gone | 11 | gone |
| tests/logs.rs | 3 | 3 | 3 | 3 |
| tests/msgraph.rs (ignored) | 13 | 13 | 5 | 5 |
| doctests | 1 (3 ignored) | 1 (3 ignored) | 1 (3 ignored) | 1 (3 ignored) |

193 tests before, 188 after (all features, doctests and ignored aside): 104 moved into src/, 5 D deleted. Default features: 95 before, 90 after.
