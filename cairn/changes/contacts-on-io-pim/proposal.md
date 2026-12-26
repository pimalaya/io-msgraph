---
cairn: change
id: contacts-on-io-pim
status: landed
created: 2026-12-21
---

# Contacts on io-pim

## Why

Cardamum moves onto io-pim's endpoints (its cairn, changes/on-endpoints), and io-pim holds the contact capabilities since its change contacts-and-calendars. The `pim` binding served the mail of Microsoft Graph alone.

## What

With `pim` and `vcard`, `MsgraphPimConfig` also serves the contact folders and their contacts, on the session of the mail, doing what Cardamum 1.0.0 does over Graph: the same requests in the same order, the same texts and codes. The mail capabilities do not change.

## Decisions

- **One configuration, one session.** The contact rows join the mail's in `CAPABILITIES` when `vcard` is on. Without it the traits are implemented empty, so that an enum of backends naming both domains compiles on any feature set.
- **Properties too long are noted.** The projection left out a line over 8 KiB without a word, and Cardamum printed nothing. The binding gives a `PimNote::TooLong` for each, as the contract asks of a backend. Printing them on Graph is a new warning, left to the application.
- **`changeKey` stays compared by a read.** No `If-Match` is sent, as in Cardamum: the rows say so, partial.
- **Shared with a calendar half.** The failures (`failed`, `is_missing`), the assembling of the rows and the hand harness of the unit tests (src/pim/hand.rs) are of no domain.
