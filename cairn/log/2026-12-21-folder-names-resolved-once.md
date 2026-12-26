---
cairn: log
change: folder-names-resolved-once
landed: 2026-12-21
---

# Folder names resolved once per session

`MsgraphSession` keeps the folder id each name resolved to (`folder_ids`, a non-public field built by `new`, under the `pim` feature), and a folder write of the binding forgets them. Himalaya v3.0.0 kept them in its client; on the endpoints each command resolved again. Capability moved: pim.
