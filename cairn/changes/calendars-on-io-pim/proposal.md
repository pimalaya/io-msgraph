---
cairn: change
id: calendars-on-io-pim
status: landed
created: 2026-12-21
---

# Calendars on io-pim

## Why

Calendula moves onto io-pim's endpoints (its cairn, changes/on-endpoints). The `pim` binding served the mail of Microsoft Graph and its contacts, not its calendars.

## What

With `pim` and `ical`, `MsgraphPimConfig` also serves the calendars and their events, on the session of the mail and the contacts, doing what Calendula 1.0.0 does over Graph: the same requests in the same order, the same texts and codes. The mail and contact capabilities do not change.

## Decisions

- **One configuration, one session.** The calendar rows join the others in `CAPABILITIES` when `ical` is on. Without it the ten traits are implemented empty.
- **A window is not compared event by event.** The contract lets a backend answer more than the window, the caller expanding the series. The binding keeps the one test Calendula made before any request, which spares the read of a series out of the window; the comparison of each event stays in the application.
- **Today comes from the host.** The exceptions of a series are read around today, and the crate reads no clock: a listing, a read and an update of events also need `Yields<TimeWall>` of the vocabulary.
- **What was a warning is a note.** A line Graph cannot hold, exceptions skipped, a series left behind: the output carries them, or the error when the write fails after them.
- **The online meeting is declared unserved.** Calendula refuses `--online-meeting` on Graph, so the row says so, though the projection does ask Graph for the meeting a document names (`X-PIMDIR-ONLINE-MEETING:TRUE`). Declaring it served would change Calendula 1.0.0: left to the owner.
- **A new version is given only when it holds.** A write answers the `changeKey` Graph gives for the master, none when occurrences were changed after it.
