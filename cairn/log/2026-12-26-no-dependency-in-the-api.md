---
cairn: log
change: no-dependency-in-the-api
landed: 2026-12-26
---

# No dependency in the API

The audit before the merge listed every type of another crate the public API names: each one makes a breaking release of that crate one of this one.

- The errors of ical-rs and vcard-rs are boxed as `Box<dyn Error + Send + Sync>` in the `Parse` variant of `MsgraphContactVcardError`, `MsgraphEventIcalError` and `MsgraphTodoTaskIcalError`, their message printed as before. No caller of the family matched on them.
- The converters keep both crates in their signatures: a document is what they take and give.

Capabilities touched: errors.
