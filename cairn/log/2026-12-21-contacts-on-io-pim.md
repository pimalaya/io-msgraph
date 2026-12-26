---
cairn: log
change: contacts-on-io-pim
landed: 2026-12-21
---

# Contacts on io-pim

`MsgraphPimConfig` serves the contact folders and their contacts with `pim` and `vcard`, taken from Cardamum's adapter: same requests, same texts and codes, on the session of the mail, which does not change. `MsgraphContact::dropped_from_vcard` names the lines too long for the stash, which the binding notes and Cardamum 1.0.0 dropped in silence.

- `MsgraphPimConfig::error_code` gives the code of a request an application ran itself, the one of the mail and of the contacts, whose raw commands then hold no table of their own; the calendars tell two refusals more.
- Spec: pim.md, six requirements on contacts; contacts-vcard.md, the lines too long.
- Tests: src/pim/contact.rs by hand, the harness of the mail tests moved to src/pim/hand.rs for both. The live case `pim_contacts` is compiled, not run: CI runs it, its job now building with `pim`.
- Cargo.toml: io-time-std patched, which io-net-std requires since 2026-12-20.
