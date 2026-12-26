---
cairn: tasks
change: shared-query-serializer
---

# Tasks

- [x] Cargo.lock re-locked: io-free 45a7cce to 840cad1, io-http 8e83850 to 08724f7, `serde` added to io-http's dependencies; nothing else moved
- [x] `client` turns on `io-http/serde` in Cargo.toml
- [x] Test `a_parameter_the_serializer_refuses_fails_the_call` (src/v1/send.rs), seen failing on a scratch copy of the code before with the line the sites had (`called Result::unwrap_err() on an Ok value: Url { .. path: "/v1.0/me/mailFolders", query: Some(""), .. }`)
- [x] `From<HttpQuerySerializeError> for MsgraphSendError` in src/v1/send.rs, giving `InvalidRequest`
- [x] src/v1/query.rs deleted, `pub mod query` dropped from src/v1/mod.rs and from its header
- [x] The thirteen sites on `http_query_serialize(params)?`: src/v1/rest/users/calendars/list.rs, contact_folders/child_folders.rs, contact_folders/list.rs, contacts/list.rs, events/calendar_view.rs, events/instances.rs, events/list.rs, mail_folders/child_folders.rs, mail_folders/list.rs, messages/delta.rs, messages/list.rs, todo/lists/list.rs and todo/tasks/list.rs
- [x] tests/coroutines.rs: `query_pairs_rename_to_odata_options` kept, on io-http's function (it pins the OData names of `MsgraphMailFolderListParams`, which io-http's tests do not)
- [x] `ReadBufferNone::default()` in the doc example of src/lib.rs, src/script.rs and tests/common.rs
- [x] src/lib.rs header and README.md no longer name a serializer of the crate
- [x] Spec folded (errors), CHANGELOG, log written, change archived
