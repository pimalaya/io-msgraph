---
cairn: log
change: calendars-on-io-pim
landed: 2026-12-21
---

# The code of a calendar request

`MsgraphPimConfig::calendar_error_code` gives the code of a calendar request an application ran itself, `error_code` and the two refusals the calendars tell beside, so that Calendula's raw commands hold no table of their own. The capabilities read it too: no code changed.

- Spec: pim.md, the codes of a failed request.
