---
cairn: log
change: calendars-on-io-pim
landed: 2026-12-21
---

# Calendars on io-pim

`MsgraphPimConfig` serves the calendars and their events with `pim` and `ical`, taken from Calendula's adapter: same requests, same texts and codes, on the session of the mail and the contacts, which do not change. What Calendula warned of comes back as notes, and a window is answered without comparing each event, the application doing it.

- Spec: pim.md, seven requirements on calendars; testing.md, the clock of the live catalogue.
- Tests: src/pim/calendar.rs by hand, the harness of src/pim/hand.rs answering the wall clock. The live case `pim_calendars` is compiled, not run: CI runs it.
- Cargo.toml: io-time-std among the dev-dependencies, the live catalogue needing a clock.
