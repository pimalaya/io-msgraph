---
cairn: delta
change: contacts-on-io-pim
---

# Delta

Into cairn/spec/pim.md, but the last requirement, into cairn/spec/contacts-vcard.md.

## ADDED Requirements

### Requirement: Contacts are served with the `vcard` feature

With `pim` and `vcard`, `MsgraphPimConfig` SHALL implement io-pim's address book and card capabilities on the same `MsgraphSession`, and `CAPABILITIES` SHALL carry their rows after the mail's. Without `vcard` the traits SHALL still be implemented, each call refused as unsupported, and their rows be absent. `card_search` SHALL be left out of the rows and refused as unsupported in both cases, the caller matching the cards it lists.

#### Scenario: A build without `vcard`
- GIVEN the `pim` feature alone
- WHEN `addressbook_list` runs
- THEN it fails coded `unsupported`, no request is sent, and no contact row is declared

### Requirement: Address books are the contact folders

`addressbook_list` SHALL give the default Contacts folder first, under the id `contacts` and as the default one, Graph not listing it, then every contact folder breadth first whatever its depth, every page of each listing read, the id standing for a missing name. `addressbook_create` SHALL answer the id Graph gives, whatever the one asked. A description or a colour, given or cleared, and an update or a deletion of the default folder SHALL be refused before any request, and an update naming nothing SHALL send none. A creation Graph refuses as `ErrorFolderExists` SHALL be coded `addressbook-duplicate`, and a folder it does not know (404, or 400 `ErrorInvalidIdMalformed`) `addressbook-not-found`, Graph's answer kept as sources.

#### Scenario: A namesake
- GIVEN an address book `Work`
- WHEN the caller creates `Work`
- THEN Graph's 409 `ErrorFolderExists` is coded `addressbook-duplicate`

### Requirement: Cards are asked by page

`card_list` SHALL ask Graph for the page alone, `$skip` past the cards before it and `$top` one more than it holds, 100 at most, and follow a next link only until that one is held, `more` telling whether it was. Nothing SHALL be kept from page to page. A failed request SHALL fail the listing whole.

#### Scenario: A short answer
- GIVEN a `take` of two, Graph answering one contact and a next link
- WHEN `card_list` runs
- THEN the next link is followed, and no further one once three contacts are held

### Requirement: A card belongs to its address book

Graph reads and writes a contact by id whatever its folder: `card_get`, `card_update` and `card_delete` SHALL read the contact first and fail coded `card-not-found`, sending no write, unless its `parentFolderId` is the address book. For the default folder, that parent SHALL be the one of the first folder Graph lists, any when it lists none.

#### Scenario: A card of another folder
- GIVEN a contact filed in the folder `Work`
- WHEN `card_delete` names it in `contacts`
- THEN it fails coded `card-not-found` and no `DELETE` is sent

### Requirement: The version of a card is its `changeKey`

The etag of a card SHALL be its `changeKey`. An update or a deletion given a version SHALL compare it with the one read just before, the double quotes around either ignored, and fail coded `precondition-failed` before the write when they differ. Given none, it SHALL go through. No `If-Match` is sent, so a write landing between the two is not caught, which the rows declare as partial.

#### Scenario: A stale version
- GIVEN a card at the version `k1`
- WHEN `card_update` runs with `if_match` `k0`
- THEN one `GET` is sent and the call fails coded `precondition-failed`

### Requirement: What a write leaves out is noted

`card_update` SHALL patch the fields the vCard changes, a null for each one it drops, and leave the others out. `card_add` and `card_update` SHALL give a `PimNote::TooLong` naming each property the projection leaves out as too long for the stash (contacts-vcard). Contents that are not UTF-8 SHALL be refused before any request, and so SHALL contents to add that are no vCard.

#### Scenario: A large photo
- GIVEN a vCard whose PHOTO is 9 KiB
- WHEN `card_add` runs
- THEN the contact is created without it and the output notes `TooLong("PHOTO")`

### Requirement: A line too long for the stash is named
A line the projection does not map and whose logical line is longer than 8 KiB SHALL be left out of the stash, and `MsgraphContact::dropped_from_vcard` SHALL give its name, upper-cased with its group, in the order of the vCard.
