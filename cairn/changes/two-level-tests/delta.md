---
cairn: delta
change: two-level-tests
---

# Delta

## ADDED Requirements

### Requirement: Tests on two levels
A unit test SHALL live in src/, in the `#[cfg(test)] mod tests` closing the file of the item it tests, and touch no network: a pure function, a type's serde, a projection, an error built directly (`MsgraphApiError::of`, `MsgraphSendError::from`). A test driving a coroutine of the public API by hand (each `HttpSend` answered in process with a canned reply through `script`, `exchange` or `refused` of tests/scripted/mod.rs, no socket, no catalogue) SHALL live in tests/coroutines.rs; a test driving a command of `MsgraphRun` by hand over the Net vocabulary SHALL live in tests/client.rs. A test installing a process-global instrument (tests/logs.rs, a capturing `log::set_logger`) SHALL live alone in its binary. The integration suite (tests/msgraph.rs, on the Microsoft test account, ignored, run by the `msgraph-tests` job) SHALL run the commands of `MsgraphRun` on an `app!` over io-net-std and io-env-std. No net module standing in for a server SHALL be mounted in a test catalogue, but the canned net module of tests/common/net.rs and its `blocking` and `futures` catalogues for the rows left to the owner (the 30 coroutine tests of Q3, `permanent_delete_posts_an_empty_object` of Q4, the async commands of Q5 and gap 7, tests/logs.rs of Q6). No item SHALL be made public for a test.

#### Scenario: A refusal built as the layer builds it
- GIVEN io-http's layer refusing a request before any byte is sent
- WHEN `MsgraphSendError::http_send_error` is tested
- THEN the refusal is built directly (`HttpSendError::UrlUnsupportedScheme`, an invalid method) in src/v1/send.rs, not run through a canned network

#### Scenario: The session profile
- GIVEN a session whose `profile` is `NetProfile(3)`
- WHEN a command runs through `MsgraphSession::run` driven by hand over `Pump::<Net, _, _>`
- THEN its first yield is a `NetYield::Connect` carrying that profile

## MODIFIED Requirements

## REMOVED Requirements

### Requirement: Public-API tests live in tests/
Replaced by "Tests on two levels": the projection, serde and error tests moved to src/, tests/resources.rs, tests/contacts_vcard.rs, tests/todo_ical.rs and tests/folding/ are gone, `refused` joined `script` in tests/scripted/mod.rs.
