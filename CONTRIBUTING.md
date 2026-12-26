# Contributing guide

Thank you for investing your time in contributing to I/O Microsoft Graph.

Whether you are a human or an AI agent, read these in order before touching the code:

1. the [Pimalaya README](https://github.com/pimalaya) for what the project is and how its repositories stack;
2. the [Pimalaya CONTRIBUTING](https://github.com/pimalaya/.github/blob/master/CONTRIBUTING.md) guide, which chains to the shared architecture and guidelines;
3. the inline header documentation, starting with src/lib.rs: it is the architecture document of this crate;
4. the [cairn/](./cairn) folder for the development history and living plans (the Cairn convention: spec/, changes/, log/).

Everything below documents only what differs from the Pimalaya standards.

## Cairn

This repository follows [Cairn](https://github.com/pimalaya/cairn): a living spec, reviewable change proposals and a dated log, kept next to the code. Non-trivial work starts with a change folder under cairn/changes, and nothing behavioural is done until its delta is folded into cairn/spec and an entry is appended to cairn/log. The activation stanza is [AGENTS.md](./AGENTS.md).

## End-to-end tests

Tests come on two levels. Unit tests live in src/, in the test module of the file they test (serde, projections, errors, pure functions); coroutines are driven by hand in tests/coroutines.rs and tests/client.rs, each request answered in process, no network nor OAuth token required. The integration suite, tests/msgraph.rs, holds 14 ignored tests (5 without the `ical`, `pim` and `vcard` features) running the commands against the live Microsoft Graph API; the `msgraph-tests` CI job runs it with an app-only token (MSGRAPH_TENANT_ID, MSGRAPH_CLIENT_ID, MSGRAPH_CLIENT_SECRET). By hand, a delegated OAuth 2.0 access token with mail read, write and send, Contacts.ReadWrite, Calendars.ReadWrite and Tasks.ReadWrite scopes does too; MSGRAPH_USER_ID is optional:

```sh
MSGRAPH_ACCESS_TOKEN="<token>" cargo test --test msgraph -- --include-ignored
```
