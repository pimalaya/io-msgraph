//! # Contacts
//!
//! The contact half of the binding: the contact folders of the mailbox as
//! address books, the contacts of one as vCards through io-msgraph's
//! `vcard` projection.
//!
//! Graph does not list the default Contacts folder, which its paths
//! address by naming none: it is the address book [`CONTACTS`], listed
//! first. It reads and writes a contact by id whatever its folder, so each
//! read, update and deletion first checks the folder of the contact read.
//!
//! Graph takes no `If-Match` on a contact, whose version is its
//! `changeKey`: a gate is compared with the one read just before the
//! write, a write landing in between not caught.

use core::str;

use alloc::{
    collections::VecDeque,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use io_free::io::Io;
use io_http::coroutine::Http;
use io_net::NetIo;
use io_pim::{
    capability::{
        PimCapability as C,
        PimSupport::{self, Full, None as Not, Partial},
    },
    collection::{
        PimCollection, PimCollectionCreateParams, PimCollectionCreated, PimCollectionDeleteParams,
        PimCollectionDeleted, PimCollectionListParams, PimCollectionUpdateParams,
        PimCollectionUpdated, PimCollections, PimItem, PimItemAddParams, PimItemAdded,
        PimItemDeleteParams, PimItemDeleted, PimItemGetParams, PimItemListParams, PimItemRead,
        PimItemUpdateParams, PimItemUpdated, PimItems, PimNote,
    },
    contact::{
        PimAddressbookCreate, PimAddressbookDelete, PimAddressbookList, PimAddressbookUpdate,
        PimCardAdd, PimCardDelete, PimCardGet, PimCardList, PimCardSearch, PimCardUpdate,
    },
    error::{PimError, PimErrorCode, Result},
};
use secrecy::SecretString;

use crate::{
    pim::{CHANGE_KEY, MsgraphPimConfig, backend, failed, is_missing},
    v1::{
        client::MsgraphSession,
        page::msgraph_page_get,
        rest::users::{
            contact_folders::{
                MsgraphContactFolder,
                child_folders::msgraph_contact_child_folder_list,
                create::msgraph_contact_folder_create,
                delete::msgraph_contact_folder_delete,
                list::{MsgraphContactFolderListParams, msgraph_contact_folder_list},
                update::msgraph_contact_folder_update,
            },
            contacts::{
                MsgraphContact,
                create::msgraph_contact_create,
                delete::msgraph_contact_delete,
                get::msgraph_contact_get,
                list::{MsgraphContactListParams, msgraph_contact_list},
                update::msgraph_contact_update,
                vcard::{MSGRAPH_CONTACT_STASH_EXPAND, MsgraphContactVcardError},
            },
        },
        send::MsgraphSendError,
    },
};

/// The rows of the contact capabilities.
pub(crate) const CAPABILITIES: &[(C, PimSupport)] = &[
    (C::AddressbookList, Full),
    (C::AddressbookCreate, Full),
    (
        C::AddressbookCreateId,
        Not("the server mints the id of an address book"),
    ),
    (
        C::AddressbookUpdate,
        Partial("the default Contacts folder cannot be renamed"),
    ),
    (
        C::AddressbookDelete,
        Partial("the default Contacts folder cannot be deleted"),
    ),
    (
        C::AddressbookUpdateDescription,
        Not("a Graph contact folder carries no description"),
    ),
    (
        C::AddressbookUpdateColor,
        Not("a Graph contact folder carries no colour"),
    ),
    (C::CardList, Full),
    (C::CardRead, Full),
    (C::CardAdd, Full),
    (C::CardUpdate, Full),
    (C::CardDelete, Full),
    (C::CardUpdateIfMatch, Partial(CHANGE_KEY)),
    (C::CardDeleteIfMatch, Partial(CHANGE_KEY)),
];

/// The id of the default Contacts folder.
const CONTACTS: &str = "contacts";

/// The most contacts one listing request asks for (`$top`).
const PAGE_SIZE: u32 = 100;

/// The refusal of a description or a colour.
const NAME_ALONE: &str = "Microsoft Graph contact folders support neither description nor color";

impl<V: NetIo> PimAddressbookList<V> for MsgraphPimConfig {
    /// The default Contacts folder first, the default one, then every
    /// folder whatever its depth, breadth first.
    async fn addressbook_list(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        _params: &PimCollectionListParams,
    ) -> Result<PimCollections> {
        let walk = async |http, auth: &_, user: &_| folders(http, auth, user).await;
        let collections = session.run(io, walk).await?;
        Ok(PimCollections { collections })
    }
}

impl<V: NetIo> PimAddressbookCreate<V> for MsgraphPimConfig {
    /// Creates the folder at the top, Graph giving its id whatever the one
    /// asked. A description or a colour is refused, no request sent; a
    /// namesake is a duplicate.
    async fn addressbook_create(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimCollectionCreateParams<'_>,
    ) -> Result<PimCollectionCreated> {
        if params.description.is_some() || params.color.is_some() {
            return Err(backend(NAME_ALONE));
        }

        let folder = MsgraphContactFolder {
            display_name: params.name.to_string(),
            ..Default::default()
        };
        let create = async |http, auth: &_, user: &_| {
            msgraph_contact_folder_create(http, auth, user, &folder).await
        };
        let created = session.run(io, create).await;
        let created = created.map_err(|err| create_error(params.name, err))?;

        Ok(PimCollectionCreated {
            id: created.response.id,
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimAddressbookUpdate<V> for MsgraphPimConfig {
    /// Renames the folder, nothing sent without a name. A description or a
    /// colour, written or cleared, and the default Contacts folder are
    /// refused, no request sent.
    async fn addressbook_update(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimCollectionUpdateParams<'_>,
    ) -> Result<PimCollectionUpdated> {
        let id = params.id;

        if params.description.is_some() || params.color.is_some() {
            return Err(backend(NAME_ALONE));
        }
        if id == CONTACTS {
            return Err(backend("The default Contacts folder cannot be updated"));
        }

        let Some(name) = params.name else {
            return Ok(PimCollectionUpdated);
        };

        let folder = MsgraphContactFolder {
            display_name: name.to_string(),
            ..Default::default()
        };
        let update = async |http, auth: &_, user: &_| {
            msgraph_contact_folder_update(http, auth, user, id, &folder).await
        };
        let updated = session.run(io, update).await;
        updated.map_err(|err| folder_error(id, err))?;
        Ok(PimCollectionUpdated)
    }
}

impl<V: NetIo> PimAddressbookDelete<V> for MsgraphPimConfig {
    /// Deletes the folder and the contacts it holds, the default Contacts
    /// folder refused, no request sent.
    async fn addressbook_delete(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimCollectionDeleteParams<'_>,
    ) -> Result<PimCollectionDeleted> {
        let id = params.id;

        if id == CONTACTS {
            return Err(backend("The default Contacts folder cannot be deleted"));
        }

        let delete = async |http, auth: &_, user: &_| {
            msgraph_contact_folder_delete(http, auth, user, id).await
        };
        let deleted = session.run(io, delete).await;
        deleted.map_err(|err| folder_error(id, err))?;
        Ok(PimCollectionDeleted)
    }
}

impl<V: NetIo> PimCardList<V> for MsgraphPimConfig {
    /// Asks Graph for the page alone (`$skip`, and `$top` one past it, to
    /// tell whether another follows, 100 at most), and follows a
    /// next link only until it is held, Graph answering fewer contacts
    /// than asked when it pleases. A failed request fails the listing
    /// whole.
    async fn card_list(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimItemListParams<'_>,
    ) -> Result<PimItems> {
        let PimItemListParams {
            collection,
            skip,
            take,
        } = *params;
        let wanted = take.map(|take| take.saturating_add(1));
        let params = list_params(skip, wanted);
        let list = async |http, auth: &_, user: &_| {
            let folder = folder(collection);
            msgraph_contact_list(http, auth, user, folder, &params, None).await
        };
        let listed = session.run(io, list).await;
        let mut page = listed
            .map_err(|err| folder_error(collection, err))?
            .response;
        let mut items = Vec::new();

        loop {
            let contacts = page.value.into_iter();
            items.extend(contacts.map(|contact| item(collection, contact)));

            if wanted.is_some_and(|wanted| items.len() >= wanted) {
                break;
            }
            let Some(next) = page.next_link else {
                break;
            };

            let get = async |http, auth: &_, _: &_| msgraph_page_get(http, auth, &next, None).await;
            page = session.run(io, get).await.map_err(failed)?.response;
        }

        let more = take.is_some_and(|take| items.len() > take);
        items.truncate(take.unwrap_or(usize::MAX));

        Ok(PimItems {
            items,
            more,
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimCardGet<V> for MsgraphPimConfig {
    /// Reads the contact, which the folder must hold.
    async fn card_get(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimItemGetParams<'_>,
    ) -> Result<PimItemRead> {
        let PimItemGetParams { collection, id } = *params;
        let expand = Some(MSGRAPH_CONTACT_STASH_EXPAND);
        let get =
            async |http, auth: &_, user: &_| held(http, auth, user, (collection, id), expand).await;
        let contact = session.run(io, get).await?;

        Ok(PimItemRead {
            item: item(collection, contact),
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimCardAdd<V> for MsgraphPimConfig {
    /// Creates the vCard as a contact of the folder, noting the properties
    /// left out as too long.
    async fn card_add(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimItemAddParams<'_>,
    ) -> Result<PimItemAdded> {
        let addressbook = params.collection;
        let vcard = vcard(params.contents)?;
        let contact = MsgraphContact::create_from_vcard(vcard).map_err(invalid)?;
        let notes = notes(vcard)?;
        let create = async |http, auth: &_, user: &_| {
            msgraph_contact_create(http, auth, user, folder(addressbook), &contact).await
        };
        let created = session.run(io, create).await;
        let created = created
            .map_err(|err| folder_error(addressbook, err))?
            .response;

        Ok(PimItemAdded {
            id: created.id,
            etag: created.change_key,
            notes,
        })
    }
}

impl<V: NetIo> PimCardUpdate<V> for MsgraphPimConfig {
    /// Reads the contact, which the folder must hold at the
    /// version given, then patches what the vCard changes of it: the
    /// changed fields, a null for each one gone. It notes the properties
    /// left out as too long. The contents the version was read with are
    /// not looked at.
    async fn card_update(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimItemUpdateParams<'_>,
    ) -> Result<PimItemUpdated> {
        let PimItemUpdateParams {
            collection,
            id,
            contents,
            if_match,
            ..
        } = *params;
        let vcard = vcard(contents)?;
        let card = (collection, id);
        let expand = Some(MSGRAPH_CONTACT_STASH_EXPAND);
        let update = async |http, auth: &_, user: &_| {
            let base = held(http, auth, user, card, expand).await?;
            check_version(&base, id, if_match)?;

            let base = base.to_vcard();
            let contact = MsgraphContact::update_from_vcard(vcard, &base).map_err(invalid)?;
            let notes = notes(vcard)?;
            let updated = msgraph_contact_update(http, auth, user, id, &contact).await;
            let updated = updated.map_err(|err| card_error(card, err))?;

            Ok(PimItemUpdated {
                etag: updated.response.change_key,
                notes,
            })
        };

        session.run(io, update).await
    }
}

impl<V: NetIo> PimCardDelete<V> for MsgraphPimConfig {
    /// Reads the contact, which the folder must hold at the
    /// version given, any without one, then deletes it.
    async fn card_delete(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimItemDeleteParams<'_>,
    ) -> Result<PimItemDeleted> {
        let PimItemDeleteParams {
            collection,
            id,
            if_match,
        } = *params;
        let card = (collection, id);
        let delete = async |http, auth: &_, user: &_| {
            let base = held(http, auth, user, card, None).await?;
            check_version(&base, id, if_match)?;

            let deleted = msgraph_contact_delete(http, auth, user, id).await;
            deleted.map_err(|err| card_error(card, err))?;
            Ok(PimItemDeleted::default())
        };

        session.run(io, delete).await
    }
}

/// Unsupported: a caller matches the cards it lists.
impl<V> PimCardSearch<V> for MsgraphPimConfig {}

/// The default Contacts folder, then every contact folder of the mailbox,
/// breadth first: the top-level ones, then the children of each in turn,
/// every page of each listing read. A folder naming no id is left out, one
/// without a name goes by its id.
async fn folders(http: Io<Http>, auth: &SecretString, user: &str) -> Result<Vec<PimCollection>> {
    let mut books = vec![PimCollection {
        id: CONTACTS.to_string(),
        name: "Contacts".to_string(),
        default: true,
        ..Default::default()
    }];
    let params = MsgraphContactFolderListParams::default();
    let mut parents = VecDeque::from([None::<String>]);

    while let Some(parent) = parents.pop_front() {
        let mut page = match parent {
            None => {
                let listed = msgraph_contact_folder_list(http, auth, user, &params).await;
                listed.map_err(failed)?.response
            }
            Some(id) => {
                let listed = msgraph_contact_child_folder_list(http, auth, user, &id, &params);
                let listed = listed.await;
                listed.map_err(|err| folder_error(&id, err))?.response
            }
        };

        loop {
            for folder in page.value {
                if folder.id.is_empty() {
                    continue;
                }

                parents.push_back(Some(folder.id.clone()));
                books.push(PimCollection {
                    name: match folder.display_name.is_empty() {
                        true => folder.id.clone(),
                        false => folder.display_name,
                    },
                    id: folder.id,
                    ..Default::default()
                });
            }

            let Some(next) = page.next_link else {
                break;
            };
            let listed = msgraph_page_get(http, auth, &next, None).await;
            page = listed.map_err(failed)?.response;
        }
    }

    Ok(books)
}

/// Reads the contact `id`, `$expand`ing `expand`, not found unless the
/// folder `addressbook` holds it, as its `parentFolderId` tells.
///
/// The id of the default Contacts folder is the parent of the folders
/// Graph lists, one of which is read; it holds every contact when Graph
/// lists none.
async fn held(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    (addressbook, id): (&str, &str),
    expand: Option<&str>,
) -> Result<MsgraphContact> {
    let read = msgraph_contact_get(http, auth, user, id, expand).await;
    let contact = read
        .map_err(|err| card_error((addressbook, id), err))?
        .response;
    let parent = contact.parent_folder_id.as_deref();

    let held = match folder(addressbook) {
        Some(folder) => parent == Some(folder),
        None => {
            let params = MsgraphContactFolderListParams {
                top: Some(1),
                select: Some("parentFolderId"),
                ..Default::default()
            };
            let listed = msgraph_contact_folder_list(http, auth, user, &params).await;
            let listed = listed.map_err(failed)?.response;
            listed.value.first().is_none_or(|folder| {
                parent.is_some() && parent == folder.parent_folder_id.as_deref()
            })
        }
    };

    if !held {
        let cause = backend("Graph files the contact in another folder");
        let text = card_missing(addressbook, id);
        return Err(cause.wrap(PimErrorCode::CardNotFound, text));
    }

    Ok(contact)
}

/// Refuses a write of the contact `id` gated on another version than the
/// `changeKey` read, the double quotes around either ignored.
fn check_version(contact: &MsgraphContact, id: &str, if_match: Option<&str>) -> Result<()> {
    let Some(expected) = if_match else {
        return Ok(());
    };

    let version = contact.change_key.as_deref();
    if version.map(|version| version.trim_matches('"')) == Some(expected.trim_matches('"')) {
        return Ok(());
    }

    let text = format!("Card `{id}` changed on Microsoft Graph since it was read");
    Err(PimError::new(PimErrorCode::PreconditionFailed, text))
}

/// The first request of a listing of `wanted` contacts past `skip`, every
/// one without it, the stash expanded.
fn list_params(skip: usize, wanted: Option<usize>) -> MsgraphContactListParams<'static> {
    let top = wanted.map_or(PAGE_SIZE, |wanted| wanted.min(PAGE_SIZE as usize) as u32);

    MsgraphContactListParams {
        top: Some(top),
        skip: (skip > 0).then(|| u32::try_from(skip).unwrap_or(u32::MAX)),
        expand: Some(MSGRAPH_CONTACT_STASH_EXPAND),
        ..Default::default()
    }
}

/// The folder the paths of `addressbook` name, none for the default
/// Contacts one.
fn folder(addressbook: &str) -> Option<&str> {
    (addressbook != CONTACTS).then_some(addressbook)
}

/// A contact of `addressbook` as a card at the version of its `changeKey`,
/// its contents the vCard it projects onto.
fn item(addressbook: &str, contact: MsgraphContact) -> PimItem {
    let vcard = contact.to_vcard();

    PimItem {
        id: contact.id,
        collection: addressbook.to_string(),
        etag: contact.change_key,
        contents: Some(vcard.into_bytes()),
        summary: None,
    }
}

/// The contents of a card as text.
fn vcard(contents: &[u8]) -> Result<&str> {
    str::from_utf8(contents).map_err(|_| backend("Card contents are not valid UTF-8"))
}

/// A note for each property of `vcard` the write leaves out as too long.
fn notes(vcard: &str) -> Result<Vec<PimNote>> {
    let dropped = MsgraphContact::dropped_from_vcard(vcard).map_err(invalid)?;
    Ok(dropped.into_iter().map(PimNote::TooLong).collect())
}

/// The failure of contents that project onto no contact.
fn invalid(err: MsgraphContactVcardError) -> PimError {
    PimError::caused(PimErrorCode::Backend, &err)
}

/// The failure of a request on the folder `id`, not found when Graph knows
/// none, its answer kept as sources.
fn folder_error(id: &str, err: MsgraphSendError) -> PimError {
    if !is_missing(&err) {
        return failed(err);
    }

    let text = format!("Addressbook `{id}` not found");
    PimError::wrapped(PimErrorCode::AddressbookNotFound, text, &err)
}

/// The failure of the creation of the folder `name`, a duplicate when its
/// parent holds one of that name, Graph's answer kept as sources.
fn create_error(name: &str, err: MsgraphSendError) -> PimError {
    if err.api().is_none_or(|api| api.code != "ErrorFolderExists") {
        return failed(err);
    }

    let text = format!("Cannot create address book `{name}`: it exists already");
    PimError::wrapped(PimErrorCode::AddressbookDuplicate, text, &err)
}

/// The failure of a request on the contact `id`, not found when Graph
/// knows none, its answer kept as sources.
fn card_error((addressbook, id): (&str, &str), err: MsgraphSendError) -> PimError {
    if !is_missing(&err) {
        return failed(err);
    }

    let text = card_missing(addressbook, id);
    PimError::wrapped(PimErrorCode::CardNotFound, text, &err)
}

/// The text of a card its address book does not hold.
fn card_missing(addressbook: &str, id: &str) -> String {
    format!("Card `{id}` not found in address book `{addressbook}`")
}

#[cfg(test)]
mod tests {
    use core::slice;

    use alloc::boxed::Box;

    use serde_json::{Value, json};

    use crate::{
        pim::{
            contact::*,
            hand::{IO, backend, hand, http, ok},
        },
        v1::send::MsgraphApiError,
    };

    const FOLDER: &str = "AAMkF";
    const CARD: &str = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Ada Byron\r\nEND:VCARD\r\n";

    /// The request lines of `written`, their paths past `/v1.0/me`.
    fn sent(written: &str) -> Vec<String> {
        let lines = written.lines().filter(|line| line.ends_with(" HTTP/1.1"));
        lines
            .map(|line| {
                line.trim_end_matches(" HTTP/1.1")
                    .replace("/v1.0/me/", "")
                    .replace("%24", "$")
            })
            .collect()
    }

    /// The methods of the requests of `written`.
    fn methods(written: &str) -> Vec<String> {
        let method = |line: String| line.split(' ').next().unwrap_or_default().to_string();
        sent(written).into_iter().map(method).collect()
    }

    /// The JSON body of the last request of `written`.
    fn body(written: &str) -> Value {
        let (_, body) = written.rsplit_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap()
    }

    /// A Graph refusal of `status` under `code`.
    fn refused(status: &str, code: &str) -> Vec<u8> {
        let error = json!({ "error": { "code": code, "message": "Refused" } });
        http(status, error)
    }

    fn deleted() -> Vec<u8> {
        b"HTTP/1.1 204 No Content\r\n\r\n".to_vec()
    }

    /// The contact `AAMk` at the version `k1`, filed in `parent`.
    fn contact_in(parent: &str) -> Vec<u8> {
        ok(json!({
            "id": "AAMk", "changeKey": "k1", "displayName": "Ada", "jobTitle": "Countess",
            "parentFolderId": parent,
        }))
    }

    /// The first of the folders Graph lists, in the default one.
    fn listed() -> Vec<u8> {
        ok(json!({ "value": [{ "id": FOLDER, "parentFolderId": "AAMkC" }] }))
    }

    fn folder_page(folders: &[(&str, &str)], next: Option<&str>) -> Vec<u8> {
        let folder = |(id, name): &(&str, &str)| json!({ "id": id, "displayName": name });
        let mut page = json!({ "value": Vec::from_iter(folders.iter().map(folder)) });
        if let Some(next) = next {
            page["@odata.nextLink"] = json!(next);
        }
        ok(page)
    }

    fn contact_page(ids: &[&str], next: Option<&str>) -> Vec<u8> {
        let contact = |id: &&str| json!({ "id": id, "changeKey": "k1", "displayName": id });
        let mut page = json!({ "value": Vec::from_iter(ids.iter().map(contact)) });
        if let Some(next) = next {
            page["@odata.nextLink"] = json!(next);
        }
        ok(page)
    }

    fn update<'a>(collection: &'a str, if_match: Option<&'a str>) -> PimItemUpdateParams<'a> {
        PimItemUpdateParams {
            collection,
            id: "AAMk",
            contents: CARD.as_bytes(),
            if_match,
            read: None,
        }
    }

    fn delete<'a>(collection: &'a str, if_match: Option<&'a str>) -> PimItemDeleteParams<'a> {
        PimItemDeleteParams {
            collection,
            id: "AAMk",
            if_match,
        }
    }

    #[test]
    fn every_folder_depth_is_listed_after_the_default_one() {
        let next = "https://graph.microsoft.com/v1.0/me/contactFolders/AAMkW/childFolders?$skip=1";
        let reads = [
            folder_page(&[("AAMkW", "Work"), ("AAMkF", ""), ("", "Nameless")], None),
            folder_page(&[("AAMkP", "Projects")], Some(next)),
            folder_page(&[("AAMkC", "Clients")], None),
            folder_page(&[], None),
            folder_page(&[], None),
            folder_page(&[], None),
        ];
        let (config, mut session) = backend();
        let list = config.addressbook_list(IO, &mut session, &PimCollectionListParams);
        let (listed, written) = hand(&reads, list);

        let books = listed.unwrap().collections;
        let books = Vec::from_iter(
            books
                .iter()
                .map(|book| (&*book.id, &*book.name, book.default)),
        );
        assert_eq!(
            books,
            [
                ("contacts", "Contacts", true),
                ("AAMkW", "Work", false),
                ("AAMkF", "AAMkF", false),
                ("AAMkP", "Projects", false),
                ("AAMkC", "Clients", false),
            ]
        );
        assert_eq!(
            sent(&written),
            [
                "GET contactFolders?",
                "GET contactFolders/AAMkW/childFolders?",
                "GET contactFolders/AAMkW/childFolders?$skip=1",
                "GET contactFolders/AAMkF/childFolders?",
                "GET contactFolders/AAMkP/childFolders?",
                "GET contactFolders/AAMkC/childFolders?",
            ]
        );
    }

    #[test]
    fn a_folder_is_created_under_the_id_graph_gives() {
        let (config, mut session) = backend();
        let params = PimCollectionCreateParams {
            id: Some("work"),
            name: "Work",
            description: None,
            color: None,
        };
        let created = http(
            "201 Created",
            json!({ "id": "AAMkW", "displayName": "Work" }),
        );
        let create = config.addressbook_create(IO, &mut session, &params);
        let (created, written) = hand(&[created], create);

        assert_eq!(created.unwrap().id, "AAMkW");
        assert_eq!(sent(&written), ["POST contactFolders"]);
        assert_eq!(body(&written), json!({ "displayName": "Work" }));
    }

    #[test]
    fn a_namesake_is_a_duplicate_and_another_refusal_is_not() {
        let create = |answer| {
            let (config, mut session) = backend();
            let params = PimCollectionCreateParams {
                name: "Work",
                id: None,
                description: None,
                color: None,
            };
            let create = config.addressbook_create(IO, &mut session, &params);
            hand(&[answer], create).0.unwrap_err()
        };

        let err = create(refused("409 Conflict", "ErrorFolderExists"));
        assert_eq!(err.code.name(), "addressbook-duplicate");
        assert_eq!(
            err.text,
            "Cannot create address book `Work`: it exists already"
        );
        assert!(err.sources.iter().any(|source| source.contains("Refused")));

        let err = create(refused("403 Forbidden", "ErrorAccessDenied"));
        assert_eq!(err.code.name(), "permission-denied");
    }

    #[test]
    fn a_folder_carries_its_name_alone() {
        let (config, mut session) = backend();

        for (description, color) in [(Some("d"), None), (None, Some("#ff0000"))] {
            let params = PimCollectionCreateParams {
                name: "Work",
                description,
                color,
                id: None,
            };
            let create = config.addressbook_create(IO, &mut session, &params);
            let (created, written) = hand(&[], create);
            assert_eq!(created.unwrap_err().text, NAME_ALONE);
            assert_eq!(written, "");
        }

        for (description, color) in [(Some(None), None), (None, Some(None))] {
            let params = PimCollectionUpdateParams {
                id: FOLDER,
                name: Some("Work"),
                description,
                color,
            };
            let update = config.addressbook_update(IO, &mut session, &params);
            let (updated, written) = hand(&[], update);
            assert_eq!(updated.unwrap_err().text, NAME_ALONE);
            assert_eq!(written, "");
        }
    }

    #[test]
    fn the_default_folder_is_neither_renamed_nor_deleted() {
        let (config, mut session) = backend();

        let params = PimCollectionUpdateParams {
            id: CONTACTS,
            name: None,
            description: None,
            color: None,
        };
        let update = config.addressbook_update(IO, &mut session, &params);
        let err = hand(&[], update).0.unwrap_err();
        assert_eq!(err.text, "The default Contacts folder cannot be updated");

        let params = PimCollectionDeleteParams { id: CONTACTS };
        let delete = config.addressbook_delete(IO, &mut session, &params);
        let err = hand(&[], delete).0.unwrap_err();
        assert_eq!(err.text, "The default Contacts folder cannot be deleted");
        assert_eq!(err.code.name(), "backend");
    }

    #[test]
    fn a_rename_patches_the_name_and_nothing_is_sent_without_one() {
        let (config, mut session) = backend();
        let mut params = PimCollectionUpdateParams {
            id: FOLDER,
            name: None,
            description: None,
            color: None,
        };
        let update = config.addressbook_update(IO, &mut session, &params);
        let (updated, written) = hand(&[], update);
        updated.unwrap();
        assert_eq!(written, "");

        params.name = Some("Friends");
        let reads = [ok(json!({ "id": FOLDER, "displayName": "Friends" }))];
        let update = config.addressbook_update(IO, &mut session, &params);
        let (updated, written) = hand(&reads, update);
        updated.unwrap();
        assert_eq!(sent(&written), ["PATCH contactFolders/AAMkF"]);
        assert_eq!(body(&written), json!({ "displayName": "Friends" }));
    }

    #[test]
    fn a_folder_graph_does_not_know_is_not_found() {
        for answer in [
            refused("404 Not Found", "ErrorItemNotFound"),
            refused("400 Bad Request", "ErrorInvalidIdMalformed"),
        ] {
            let (config, mut session) = backend();
            let params = PimCollectionDeleteParams { id: "nope" };
            let delete = config.addressbook_delete(IO, &mut session, &params);
            let err = hand(slice::from_ref(&answer), delete).0.unwrap_err();
            assert_eq!(err.code.name(), "addressbook-not-found");
            assert_eq!(err.text, "Addressbook `nope` not found");
            assert!(err.sources.iter().any(|source| source.contains("Refused")));

            let (config, mut session) = backend();
            let params = PimItemListParams {
                collection: "nope",
                skip: 0,
                take: None,
            };
            let list = config.card_list(IO, &mut session, &params);
            let err = hand(&[answer], list).0.unwrap_err();
            assert_eq!(err.code.name(), "addressbook-not-found");
        }
    }

    #[test]
    fn a_first_request_asks_for_one_contact_past_the_page() {
        let params = |skip, wanted| {
            let params = list_params(skip, wanted);
            (params.top, params.skip)
        };

        assert_eq!(params(0, Some(3)), (Some(3), None));
        assert_eq!(params(4, Some(3)), (Some(3), Some(4)));
        assert_eq!(params(0, None), (Some(100), None));
        assert_eq!(params(0, Some(500)), (Some(100), None));
        assert_eq!(params(usize::MAX, None), (Some(100), Some(u32::MAX)));
    }

    #[test]
    fn a_page_follows_a_next_link_only_until_it_is_held() {
        let next = "https://graph.microsoft.com/v1.0/me/contacts?$skip=7";
        let page = |reads: &[Vec<u8>], take| {
            let (config, mut session) = backend();
            let params = PimItemListParams {
                collection: CONTACTS,
                skip: 4,
                take,
            };
            let list = config.card_list(IO, &mut session, &params);
            let (listed, written) = hand(reads, list);
            let listed = listed.unwrap();
            let ids = Vec::from_iter(listed.items.into_iter().map(|item| item.id));
            (ids, listed.more, sent(&written).len())
        };
        let ids = |ids: &[&str]| Vec::from_iter(ids.iter().map(|id| id.to_string()));

        let held = [contact_page(&["a", "b", "c"], Some(next))];
        assert_eq!(page(&held, Some(2)), (ids(&["a", "b"]), true, 1));

        let short = [contact_page(&["a"], Some(next)), contact_page(&["b"], None)];
        assert_eq!(page(&short, Some(2)), (ids(&["a", "b"]), false, 2));
        assert_eq!(page(&short, None), (ids(&["a", "b"]), false, 2));
    }

    #[test]
    fn a_card_listed_carries_its_version_and_its_vcard() {
        let (config, mut session) = backend();
        let params = PimItemListParams {
            collection: FOLDER,
            skip: 0,
            take: Some(2),
        };
        let list = config.card_list(IO, &mut session, &params);
        let (listed, written) = hand(&[contact_page(&["Ada"], None)], list);

        let listed = listed.unwrap();
        let [item] = &listed.items[..] else {
            panic!("one card");
        };
        assert_eq!((&*item.id, &*item.collection), ("Ada", FOLDER));
        assert_eq!(item.etag.as_deref(), Some("k1"));
        let vcard = str::from_utf8(item.contents.as_deref().unwrap()).unwrap();
        assert!(vcard.contains("FN:Ada\r\n"), "{vcard}");

        let [request] = &sent(&written)[..] else {
            panic!("one request");
        };
        assert!(request.starts_with("GET contactFolders/AAMkF/contacts?"));
        assert!(request.contains("$top=3"), "{request}");
        assert!(request.contains("$expand="), "{request}");
    }

    #[test]
    fn a_next_page_refused_fails_the_listing() {
        let next = "https://graph.microsoft.com/v1.0/me/contacts?$skip=1";
        let reads = [
            contact_page(&["a"], Some(next)),
            refused("429 Too Many Requests", "TooManyRequests"),
        ];
        let (config, mut session) = backend();
        let params = PimItemListParams {
            collection: CONTACTS,
            skip: 0,
            take: None,
        };
        let list = config.card_list(IO, &mut session, &params);
        let err = hand(&reads, list).0.unwrap_err();
        assert_eq!(err.code.name(), "rate-limited");
    }

    #[test]
    fn a_contact_of_another_folder_is_not_found_and_not_written() {
        for (book, reads) in [
            (FOLDER, vec![contact_in("AAMkG")]),
            (CONTACTS, vec![contact_in(FOLDER), listed()]),
        ] {
            let (config, mut session) = backend();
            let params = PimItemGetParams {
                collection: book,
                id: "AAMk",
            };
            let get = config.card_get(IO, &mut session, &params);
            let err = hand(&reads, get).0.unwrap_err();
            assert_eq!(err.code.name(), "card-not-found");
            assert_eq!(
                err.text,
                format!("Card `AAMk` not found in address book `{book}`")
            );
            assert_eq!(err.sources, ["Graph files the contact in another folder"]);

            let (config, mut session) = backend();
            let params = update(book, None);
            let update = config.card_update(IO, &mut session, &params);
            let (updated, written) = hand(&reads, update);
            assert_eq!(updated.unwrap_err().code.name(), "card-not-found");
            assert_eq!(methods(&written), vec!["GET"; reads.len()]);

            let (config, mut session) = backend();
            let params = delete(book, None);
            let delete = config.card_delete(IO, &mut session, &params);
            let (deleted, written) = hand(&reads, delete);
            assert_eq!(deleted.unwrap_err().code.name(), "card-not-found");
            assert_eq!(methods(&written), vec!["GET"; reads.len()]);
        }
    }

    #[test]
    fn the_default_folder_holds_what_the_parent_of_the_others_does() {
        let none = ok(json!({ "value": [] }));

        for folders in [listed(), none] {
            let (config, mut session) = backend();
            let params = PimItemGetParams {
                collection: CONTACTS,
                id: "AAMk",
            };
            let get = config.card_get(IO, &mut session, &params);
            let (read, written) = hand(&[contact_in("AAMkC"), folders], get);
            assert_eq!(read.unwrap().item.collection, CONTACTS);

            let sent = sent(&written);
            assert_eq!(sent.len(), 2);
            assert_eq!(sent[1], "GET contactFolders?$top=1&$select=parentFolderId");
        }
    }

    #[test]
    fn a_stale_version_is_refused_before_the_write() {
        let text = "Card `AAMk` changed on Microsoft Graph since it was read";

        let (config, mut session) = backend();
        let params = update(FOLDER, Some("k0"));
        let update = config.card_update(IO, &mut session, &params);
        let (updated, written) = hand(&[contact_in(FOLDER)], update);
        let err = updated.unwrap_err();
        assert_eq!(err.code.name(), "precondition-failed");
        assert_eq!((&*err.text, err.sources.len()), (text, 0));
        assert_eq!(methods(&written), ["GET"]);
        assert!(sent(&written)[0].contains("$expand="));

        let (config, mut session) = backend();
        let params = delete(FOLDER, Some("k0"));
        let delete = config.card_delete(IO, &mut session, &params);
        let (deleted, written) = hand(&[contact_in(FOLDER)], delete);
        let err = deleted.unwrap_err();
        assert_eq!(err.code.name(), "precondition-failed");
        assert_eq!(sent(&written), ["GET contacts/AAMk"]);
    }

    #[test]
    fn the_version_read_quoted_or_not_or_none_lets_a_write_through() {
        for if_match in [Some("\"k1\""), Some("k1"), None] {
            let (config, mut session) = backend();
            let params = update(FOLDER, if_match);
            let reads = [
                contact_in(FOLDER),
                ok(json!({ "id": "AAMk", "changeKey": "k2" })),
            ];
            let update = config.card_update(IO, &mut session, &params);
            let (updated, written) = hand(&reads, update);
            assert_eq!(updated.unwrap().etag.as_deref(), Some("k2"));
            assert_eq!(methods(&written), ["GET", "PATCH"], "{if_match:?}");

            let (config, mut session) = backend();
            let params = delete(FOLDER, if_match);
            let delete = config.card_delete(IO, &mut session, &params);
            let (done, written) = hand(&[contact_in(FOLDER), deleted()], delete);
            done.unwrap();
            assert_eq!(methods(&written), ["GET", "DELETE"], "{if_match:?}");
        }
    }

    #[test]
    fn an_update_clears_what_the_card_dropped_and_leaves_the_rest() {
        let read = ok(json!({
            "id": "AAMk", "changeKey": "k1", "displayName": "Ada Byron",
            "jobTitle": "Countess", "parentFolderId": FOLDER,
        }));
        let reads = [read, ok(json!({ "id": "AAMk", "changeKey": "k2" }))];
        let (config, mut session) = backend();
        let params = update(FOLDER, None);
        let update = config.card_update(IO, &mut session, &params);
        let (updated, written) = hand(&reads, update);
        updated.unwrap();

        let patch = body(&written);
        assert_eq!(patch.get("jobTitle"), Some(&Value::Null), "{patch}");
        assert_eq!(patch.get("mobilePhone"), None, "{patch}");
        assert_eq!(patch.get("personalNotes"), None, "{patch}");
    }

    #[test]
    fn a_property_too_long_is_noted_and_left_out() {
        let photo = "A".repeat(9 * 1024);
        let contents = CARD.replace("END:", &format!("item1.PHOTO:{photo}\r\nX-KEPT:1\r\nEND:"));
        let left_out = [PimNote::TooLong("ITEM1.PHOTO".to_string())];

        let (config, mut session) = backend();
        let params = PimItemAddParams {
            collection: CONTACTS,
            contents: contents.as_bytes(),
        };
        let created = http("201 Created", json!({ "id": "AAMk", "changeKey": "k1" }));
        let add = config.card_add(IO, &mut session, &params);
        let (added, written) = hand(&[created], add);
        let added = added.unwrap();
        assert_eq!((&*added.id, added.etag.as_deref()), ("AAMk", Some("k1")));
        assert_eq!(added.notes, left_out);
        assert_eq!(sent(&written), ["POST contacts"]);
        assert!(written.contains("X-KEPT:1"), "the short lines are stashed");
        assert!(!written.contains("PHOTO"));

        let (config, mut session) = backend();
        let params = PimItemUpdateParams {
            contents: contents.as_bytes(),
            ..update(FOLDER, None)
        };
        let reads = [contact_in(FOLDER), ok(json!({ "id": "AAMk" }))];
        let update = config.card_update(IO, &mut session, &params);
        let updated = hand(&reads, update).0.unwrap();
        assert_eq!(updated.notes, left_out);
    }

    #[test]
    fn contents_that_are_no_vcard_are_refused_before_any_request() {
        for (contents, text) in [
            (&b"\xff"[..], "Card contents are not valid UTF-8"),
            (&b"nope"[..], "Invalid vCard"),
        ] {
            let (config, mut session) = backend();
            let params = PimItemAddParams {
                collection: FOLDER,
                contents,
            };
            let add = config.card_add(IO, &mut session, &params);
            let (added, written) = hand(&[], add);
            let err = added.unwrap_err();
            assert_eq!(err.code.name(), "backend");
            assert!(err.text.starts_with(text), "{}", err.text);
            assert_eq!(written, "");
        }

        let (config, mut session) = backend();
        let params = PimItemUpdateParams {
            contents: b"\xff",
            ..update(FOLDER, None)
        };
        let update = config.card_update(IO, &mut session, &params);
        let (updated, written) = hand(&[], update);
        assert_eq!(
            updated.unwrap_err().text,
            "Card contents are not valid UTF-8"
        );
        assert_eq!(written, "");
    }

    #[test]
    fn a_refused_contact_is_coded() {
        let code = |status, code: &str| {
            let answer = json!({ "error": { "code": code, "message": "Refused" } }).to_string();
            let err = MsgraphApiError::parse(status, [], answer.as_bytes());
            card_error((CONTACTS, "AAMk"), MsgraphSendError::Api(Box::new(err)))
                .code
                .name()
        };

        assert_eq!(code(404, "ErrorItemNotFound"), "card-not-found");
        assert_eq!(code(400, "ErrorInvalidIdMalformed"), "card-not-found");
        assert_eq!(code(400, "ErrorInvalidRequest"), "backend");
        assert_eq!(code(401, "InvalidToken"), "secret");
        assert_eq!(code(403, "ErrorAccessDenied"), "permission-denied");
        assert_eq!(code(429, "TooManyRequests"), "rate-limited");
        assert_eq!(code(507, "ErrorQuotaExceeded"), "quota-exceeded");
        assert_eq!(code(400, "ErrorQuotaExceeded"), "quota-exceeded");
        assert_eq!(code(500, "ErrorInternalServerError"), "backend");
    }
}
