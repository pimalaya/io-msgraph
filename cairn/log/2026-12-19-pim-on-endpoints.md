---
cairn: log
change: pim-on-endpoints
landed: 2026-12-19
---

# The pim binding on io-pim's endpoints

Driven by io-pim's change endpoints-by-delegation (io-pim cairn/changes/endpoints-by-delegation), which took over the binding shape of the-account-layer (io-pim cairn/changes/the-account-layer): the capability traits implemented on the binding's configuration, the session lent by the caller, params structs in and output structs out, the token given in clear instead of asked of the host. No change folder here: the change is recorded in io-pim.

- 7446b9c: `MsgraphPimBackend` is gone; io-pim's capabilities are implemented on `MsgraphPimConfig` (`user_id`, `alpn`) with `type Session = MsgraphSession`, each method taking `&self` and the lent `&mut MsgraphSession`. `PimSessionOpen` builds the session on the token in clear as a bearer credential, no request sent, keeps it by doing nothing and closes it by closing the layer's connections; `PimSession::handles` gives the layer's handles. The `Yields<PimSecretGet>` bounds left every impl. A request refused with 401 is coded `Secret`. `message_file` sends nothing, Graph having filed the sent copy, while `message_add` stays refused. io-pim and io-http became path patches.
- 6c7e045, 2cc52b4, 2a51ff2: the mailbox, message, flag, search and vacation capabilities take their params structs and give their outputs (`PimMailboxCreated`, `PimMailboxRenamed`, `PimMailboxDeleted`, `PimFlagged` with the flags' spellings, and so on); the listing gives no aliases.
- 00b3a78: `MsgraphPimConfig::profile`, the `NetProfile` the opened session carries, so that one App serves several endpoints on their own network settings. Test: `a_session_connects_with_the_profile_of_the_configuration`.
- 3cd5694: the `MessageFile` row (partial), which io-pim's send composition routes the copy by; io-process joined the path patches.
- 8f6e078: pimalaya-config, io-fs and io-notify patched in Cargo.toml for io-pim's secret source; no code change.
- The futures of the impls are `Send`, which io-pim's `Send` capability traits now require; nothing changed here for it.

Capabilities moved: pim is new, with "The contract is implemented on the configuration", "A session opens on the token in clear", "Graph files every message it sends" and "Outputs carry what the caller reads off the backend". No earlier requirement of the binding existed to remove: its secret requests were never in the spec.
