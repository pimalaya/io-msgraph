---
cairn: tasks
change: family-alignment
---

# Tasks

- [x] Re-lock io-http on its pushed `coroutine-v2` head (910c308)
- [x] Ruling 5: `http_auth: &SecretString` in 70 source files, the trait pair, the std client and its options; tests build `SecretString::from("Bearer ..")`, the line-break refusal test unchanged and passing
- [x] Ruling 8: `MsgraphUrlLog` removed, `HttpUrlLog` at every site; `a_redirect_fails_with_its_url_kept_out_of_the_message` asserts the new shown form, its secret assertions unchanged; `a_logged_url_keeps_no_userinfo_nor_query` removed with the type it tested
- [x] Ruling 6: two-arm `http_send_error`, `send_error` removed, `api` kept
- [x] Ruling 9: ALPN kept unless given; `std_client_offers_http11_unless_the_options_name_protocols`, seen failing on the old copy (`left: []`); `std_client_debug_hides_its_credential`
- [x] Ruling 10: `client` gating, `[[test]]` targets with `required-features`
- [x] Ruling 11: `send` to `raw`, singular targets, tests naming a renamed function renamed with it
- [x] Rulings 3, 3a, 7: `MSGRAPH_READ_TIMEOUT` at 60 s, trait docs
- [x] Ruling 13: src/script.rs
- [x] CHANGELOG, README, lib.rs docs
- [x] Checks: fmt, test, clippy (all features, `--no-default-features`, `--no-default-features --features client`), doc, `--no-default-features --all-targets`, the CI's `--features ical,vcard --test msgraph` build
- [x] Spec folded, log written, change archived
