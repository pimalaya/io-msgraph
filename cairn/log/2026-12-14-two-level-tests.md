---
cairn: log
change: two-level-tests
landed: 2026-12-14
---

# Two levels of tests (partial)

Applied the change two-level-tests except the rows left to the owner; the change stays active.

- 104 pure tests moved from tests/ into the test modules of src/: the vCard, iCalendar event and To Do projections, the serde of `MsgraphField`, `MsgraphPage`, calendars, messages, events, To Do lists, the folder list query, the batch response, and the errors of src/v1/send.rs and src/v1/client.rs. The 7 that ran through the canned net module now build their value directly (`MsgraphApiError::of`, `MsgraphSendError::from` on the refusal io-http's layer builds).
- tests/resources.rs, tests/contacts_vcard.rs, tests/todo_ical.rs and tests/folding/ are gone; tests/events_ical.rs keeps `a_stashed_alarm_reads_back_whole` (Q7).
- tests/coroutines.rs: 19 tests rewritten by hand on tests/scripted/mod.rs (`exchange`, `json`, `raw`, and `refused` moved there); 30 D (Q3) and `permanent_delete_posts_an_empty_object` (Q4) stay on the canned net module.
- tests/client.rs: `a_command_connects_with_the_session_profile` driven by hand over `Pump::<Net, _, _>`; 4 D deleted; the async tests stay on the `futures` catalogue (Q5, gap 7).
- tests/msgraph.rs (live, compiled only): permanent deletes asserted, delta removal rows for messages and contacts, page size and `Preference-Applied`, `internetMessageHeaders` of a MIME import, To Do task paging through `msgraph_todo_task_list_from_link`, `request_id` on a 404.
- Inline-qualified `io_free::` macro paths replaced by `use`.

Capabilities moved: testing ("Public-API tests live in tests/" replaced by "Tests on two levels").
