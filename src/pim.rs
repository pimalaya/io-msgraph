//! # PIM
//!
//! Microsoft Graph as a backend of io-pim's contract: [`MsgraphPimConfig`]
//! lists the mail folders as mailboxes and the envelopes of one, searches
//! them, reads a message, sends one, Graph filing its copy itself, writes
//! the flags of messages, copies, moves and deletes them, on the
//! [`MsgraphSession`] its caller lends: the credential and the HTTP
//! connections.
//!
//! With the `vcard` feature, it also serves the contact folders as address
//! books and their contacts as cards, and with the `ical` feature the
//! calendars and their events, on the same configuration and the same
//! session. Without the feature of a domain, its capabilities are refused
//! and left out of the declaration.
//!
//! It declares what it serves, each capability with its level and its
//! note (io-pim's `PimCapabilities`), the others answered `Unsupported`.
//! It opens the session on the token given in clear, no request sent, and
//! closes it by closing its connections (`PimSessionOpen`); the HTTP layer
//! reconnecting itself, the session is never lost.

#[cfg(feature = "ical")]
mod calendar;
#[cfg(feature = "vcard")]
mod contact;
#[cfg(test)]
mod hand;

use core::{error::Error, time::Duration};

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};

use chrono::DateTime;
use io_free::{buffer::Handle, io::Io};
use io_net::{NetIo, connect::NetProfile};
use io_pim::{
    capability::{
        PimCapabilities, PimCapability as C, PimSearchOption as O,
        PimSupport::{self, Full, None as Not, Partial},
    },
    error::{PimError, PimErrorCode, Result, pim_text_sanitize},
    mail::{
        envelope::{PimAddress, PimEnvelope, PimEnvelopeList, PimEnvelopeListParams, PimEnvelopes},
        flag::{
            PimFlag, PimFlagIana, PimFlagOp, PimFlagWrite, PimFlagWriteParams, PimFlagged,
            pim_flag_spellings, pim_flags,
        },
        header::pim_message_id,
        mailbox::{
            PimMailbox, PimMailboxCreate, PimMailboxCreateParams, PimMailboxCreated,
            PimMailboxDelete, PimMailboxDeleteParams, PimMailboxDeleted, PimMailboxList,
            PimMailboxListParams, PimMailboxRename, PimMailboxRenameParams, PimMailboxRenamed,
            PimMailboxRole, PimMailboxes, pim_mailbox_duplicate,
        },
        message::{
            PimDeletion, PimMessage, PimMessageAdd, PimMessageAddParams, PimMessageAdded,
            PimMessageCopy, PimMessageCopyParams, PimMessageFileParams, PimMessageGet,
            PimMessageGetParams, PimMessageMove, PimMessageTrash, PimMessagesDeleted,
            PimMessagesDone, PimSubmit, PimSubmitOutput, PimSubmitParams, pim_message_missing,
        },
        search::{
            PimEnvelopeSearch, PimEnvelopeSearchParams, PimSearchDay, PimSearchFilter,
            PimSearchText, pim_envelopes_sort, pim_search_unsupported,
        },
        vacation::{PimVacationGet, PimVacationSet},
    },
    session::{PimBackend, PimSession, PimSessionOpen},
};
use io_time::{TimeAsk, TimeIo};
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};

use crate::v1::{
    client::MsgraphSession,
    field::MsgraphField,
    page::{MsgraphPage, msgraph_page_get},
    rest::{
        batch::{MsgraphBatchRequest, MsgraphBatchResponse, msgraph_batch},
        users::{
            mail_folders::{
                MsgraphMailFolder,
                child_folders::msgraph_mail_child_folder_list,
                create::msgraph_mail_folder_create,
                delete::msgraph_mail_folder_delete,
                get::msgraph_mail_folder_get,
                list::{MsgraphMailFolderListParams, msgraph_mail_folder_list},
                r#move::msgraph_mail_folder_move,
                update::msgraph_mail_folder_update,
            },
            messages::{
                MsgraphFlagStatus, MsgraphFollowupFlag, MsgraphImportance, MsgraphMessage,
                MsgraphRecipient,
                get::msgraph_message_get,
                get_raw::msgraph_message_get_raw,
                list::{MsgraphMessageListParams, msgraph_message_list},
                update::msgraph_message_update,
            },
            send_mail::msgraph_mail_send_mime,
        },
    },
    send::{MsgraphApiError, MsgraphSendError, path_segment, user_path},
};

/// The refusal of an instant, KQL comparing days alone.
const GRAPH_DAYS: &str = "search compares days; give a day or `today`";

/// Why no flag is searched.
const GRAPH_FLAG: &str = "search has no flag property";

/// What a page-local sort leaves out.
const PAGE_SORT: &str = "sorts the fetched page only";

/// The message fields an envelope reads, in one round trip.
const ENVELOPE_SELECT: &str = "id,subject,from,toRecipients,sentDateTime,receivedDateTime,isRead,isDraft,hasAttachments,internetMessageId,importance,flag,categories";
/// Each well-known folder carrying a role, by its name.
const ROLES: [(&str, PimMailboxRole); 6] = [
    ("inbox", PimMailboxRole::Inbox),
    ("sentitems", PimMailboxRole::Sent),
    ("drafts", PimMailboxRole::Drafts),
    ("deleteditems", PimMailboxRole::Trash),
    ("junkemail", PimMailboxRole::Junk),
    ("archive", PimMailboxRole::Archive),
];
/// The well-known folder names Graph v1.0 takes in place of an id.
const WELL_KNOWN: [&str; 17] = [
    "archive",
    "clutter",
    "conflicts",
    "conversationhistory",
    "deleteditems",
    "drafts",
    "inbox",
    "junkemail",
    "localfailures",
    "msgfolderroot",
    "outbox",
    "recoverableitemsdeletions",
    "scheduled",
    "searchfolders",
    "sentitems",
    "serverfailures",
    "syncissues",
];
/// The levels of a nested folder's name are joined with it.
const FOLDER_DELIMITER: char = '/';
/// The folders a listing page asks for.
const FOLDERS_TOP: u32 = 100;
/// The largest page of messages Graph serves.
const MESSAGES_MAX_TOP: u32 = 1000;
/// The calls one batch holds: Graph throttles past four concurrent
/// requests per mailbox.
const BATCH_SIZE: usize = 4;
/// How many times a throttled call is sent again.
const BATCH_RETRIES: usize = 3;
/// The longest `Retry-After` honoured between two tries, in seconds.
const BATCH_MAX_WAIT: u64 = 10;

/// What a version compared by a read of its own leaves open.
#[cfg(any(feature = "ical", feature = "vcard"))]
const CHANGE_KEY: &str = "checked by a read, a write in between not caught";

/// The rows of the mail capabilities.
const MAIL: &[(C, PimSupport)] = &[
    (C::MailboxList, Full),
    (C::EnvelopeList, Full),
    (C::MessageRead, Full),
    (C::AttachmentList, Full),
    (C::MessageMove, Full),
    (C::FlagsSeen, Full),
    (C::FlagsFlagged, Full),
    (C::Search(O::Text), Full),
    (C::Search(O::Title), Full),
    (C::Search(O::Body), Full),
    (C::Search(O::From), Full),
    (C::Search(O::To), Full),
    (C::Search(O::Cc), Full),
    (C::Search(O::Bcc), Full),
    (C::Search(O::With), Full),
    (C::Search(O::IsRead), Not(GRAPH_FLAG)),
    (C::Search(O::IsFlagged), Not(GRAPH_FLAG)),
    (C::Search(O::IsAnswered), Not(GRAPH_FLAG)),
    (C::Search(O::IsDraft), Not(GRAPH_FLAG)),
    (C::Search(O::Tag), Not(GRAPH_FLAG)),
    (C::Search(O::HasAttachment), Full),
    (C::Search(O::Date), Full),
    (C::Search(O::DateInstant), Not(GRAPH_DAYS)),
    (
        C::Search(O::Mid),
        Partial("alone, Graph taking no `$filter` beside `$search`"),
    ),
    (C::Search(O::SortNewestFirst), Partial(PAGE_SORT)),
    (C::Search(O::SortOldestFirst), Partial(PAGE_SORT)),
    (C::Search(O::SortTitle), Partial(PAGE_SORT)),
    (C::Search(O::SortSender), Partial(PAGE_SORT)),
    (
        C::Search(O::SortRelevance),
        Not("no ranking without a local index"),
    ),
    (
        C::MailboxCreate,
        Partial("nested: created at the top, then moved"),
    ),
    (C::MailboxRename, Full),
    (
        C::MailboxDelete,
        Partial("the folders it holds are deleted with it"),
    ),
    (
        C::FlagsImportant,
        Partial("`importance: high`, the sender's priority"),
    ),
    (
        C::FlagsJunk,
        Not("no junk mark; move to the Junk Email folder"),
    ),
    (
        C::Vacation,
        Not("kept in `mailboxSettings`, not covered yet"),
    ),
    (
        C::EnvelopeSearch,
        Partial("KQL words, results in relevance order"),
    ),
    (C::MessageAdd, Not("Graph creates drafts only")),
    (
        C::MessageFile,
        Partial("the server files every sent message itself"),
    ),
    (C::MessageCopy, Full),
    (C::MessageRemove, Full),
    (C::MessageTrash, Full),
    (C::FlagsAnswered, Not("Graph has no field for it")),
    (C::FlagsDraft, Not("Graph's `isDraft` is read-only")),
    (C::Submit, Full),
    (
        C::SubmitCopy,
        Partial("always filed in Sent Items by the server"),
    ),
];
/// The rows of each domain compiled.
const DOMAINS: &[&[(C, PimSupport)]] = &[
    MAIL,
    #[cfg(feature = "vcard")]
    contact::CAPABILITIES,
    #[cfg(feature = "ical")]
    calendar::CAPABILITIES,
];
/// The rows of every domain compiled, in one list.
const ROWS: [(C, PimSupport); row_count(DOMAINS)] = row_list(DOMAINS);

/// The Graph account: the owner of the mailbox and the protocols an
/// `https` connection offers through ALPN, the OAuth 2.0 token given in
/// clear when the session opens.
pub struct MsgraphPimConfig {
    /// The owner of the mailbox, `me`, a user id or a principal name.
    pub user_id: String,
    /// The protocols an `https` connection offers through ALPN.
    pub alpn: Vec<String>,
    /// The network settings (TLS, proxy) every request connects with, as
    /// the application numbers them in its net module: the session opened
    /// carries it ([`MsgraphSession::profile`]), so every request of every
    /// capability connects with it.
    pub profile: NetProfile,
}

impl MsgraphPimConfig {
    /// The code a failed request gives a mail or a contact capability,
    /// read without taking the error: `secret`, `quota-exceeded`,
    /// `rate-limited` or `permission-denied` as Graph refused it, else
    /// `backend`. An answer naming no such resource is `backend` too, only
    /// its caller knowing what it named.
    ///
    /// The calendar capabilities tell two refusals more, which
    /// `calendar_error_code` reads (`ical` feature).
    pub fn error_code(err: &MsgraphSendError) -> PimErrorCode {
        let code = err.api().and_then(refusal);
        code.unwrap_or(PimErrorCode::Backend)
    }
}

/// The folders under `parent`, the top when `None`, every page read;
/// with `namesake`, the hidden ones too, and the pages only up to the
/// first holding a folder of that name.
async fn children<V: NetIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    parent: Option<&str>,
    namesake: Option<&str>,
) -> Result<Vec<MsgraphMailFolder>> {
    let params = MsgraphMailFolderListParams {
        top: Some(FOLDERS_TOP),
        include_hidden_folders: namesake.map(|_| true),
        ..Default::default()
    };
    let list = async |http, auth: &_, user: &_| match parent {
        Some(id) => msgraph_mail_child_folder_list(http, auth, user, id, &params).await,
        None => msgraph_mail_folder_list(http, auth, user, &params).await,
    };
    let mut page = session.run(io, list).await.map_err(failed)?.response;
    let mut folders = Vec::new();

    loop {
        folders.append(&mut page.value);

        let held = |name| folders.iter().any(|folder| folder.display_name == name);
        if namesake.is_some_and(held) {
            return Ok(folders);
        }

        let Some(next) = page.next_link else {
            return Ok(folders);
        };
        let get = async |http, auth: &_, _: &_| msgraph_page_get(http, auth, &next, None).await;
        page = session.run(io, get).await.map_err(failed)?.response;
    }
}

/// Every folder named by its path, each followed by its children;
/// with `path`, only the one at that path, walking only the folders
/// leading to it.
async fn folders<V: NetIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    path: Option<&str>,
) -> Result<Vec<(String, MsgraphMailFolder)>> {
    let top = children(io, session, None, None).await?.into_iter().rev();
    let mut stack = Vec::from_iter(top.map(|folder| (String::new(), folder)));
    let mut folders = Vec::new();

    while let Some((prefix, folder)) = stack.pop() {
        let name = format!("{prefix}{}", folder.display_name);
        let prefix = format!("{name}{FOLDER_DELIMITER}");
        let named = path.is_none_or(|path| path == name);
        let nested = folder.child_folder_count.unwrap_or(0) > 0
            && path.is_none_or(|path| path.starts_with(&prefix));
        let id = folder.id.clone();

        if named {
            folders.push((name, folder));
        }

        if nested {
            let children = children(io, session, Some(&id), None)
                .await?
                .into_iter()
                .rev();
            stack.extend(children.map(|child| (prefix.clone(), child)));
        }
    }

    Ok(folders)
}

/// The id of the folder Graph knows by `value`, else its answer when
/// it knows none: 404, 400 `ErrorInvalidIdMalformed`, or a value no
/// path segment carries.
async fn folder_id<V: NetIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    value: &str,
) -> Result<core::result::Result<String, MsgraphSendError>> {
    let get =
        async |http, auth: &_, user: &_| msgraph_mail_folder_get(http, auth, user, value).await;

    match session.run(io, get).await {
        Ok(folder) => Ok(Ok(folder.response.id)),
        Err(err) => {
            let malformed = err
                .api()
                .is_some_and(|api| api.status == 400 && api.code == "ErrorInvalidIdMalformed");
            let invalid = matches!(err, MsgraphSendError::InvalidRequest(_));
            match malformed || invalid || err.status() == Some(404) {
                true => Ok(Err(err)),
                false => Err(failed(err)),
            }
        }
    }
}

/// The id of the folder `mailbox` names, as [`lookup`] finds it, asked once
/// a session: kept until a folder is written here, a name of no folder
/// asked again.
async fn resolve<V: NetIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    mailbox: &str,
) -> Result<String> {
    if let Some(id) = session.folder_ids.get(mailbox) {
        return Ok(id.clone());
    }

    let id = lookup(io, session, mailbox).await?;
    session.folder_ids.insert(mailbox.to_string(), id.clone());
    Ok(id)
}

/// The id of the folder `mailbox` names: as an id first when shaped
/// like one (a hidden folder), then as a path, then by the well-known
/// name of its role or spelling. Several at one path are refused, none
/// is `mailbox-not-found` with Graph's last answer.
async fn lookup<V: NetIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    mailbox: &str,
) -> Result<String> {
    let shaped = mailbox.len() >= 32
        && mailbox
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_=".contains(&byte));
    let well_known = match PimMailboxRole::known(mailbox) {
        Some(role) => ROLES.iter().find(|r| r.1 == role).map(|r| r.0),
        None => WELL_KNOWN
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(mailbox)),
    };
    let mut unknown = None;

    if shaped {
        match folder_id(io, session, mailbox).await? {
            Ok(id) => return Ok(id),
            Err(err) => unknown = Some(err),
        }
    }

    let named = folders(io, session, Some(mailbox)).await?;
    match Vec::from_iter(named.iter().map(|f| f.1.id.as_str())).as_slice() {
        [] => {}
        [id] => return Ok(id.to_string()),
        ids => {
            let text = format!(
                "Several mailboxes are named `{mailbox}` ({}): pass the mailbox id",
                ids.join(", ")
            );
            return Err(PimError::new(PimErrorCode::Backend, text));
        }
    }

    if let Some(name) = well_known {
        match folder_id(io, session, name).await? {
            Ok(id) => return Ok(id),
            Err(err) => unknown = Some(err),
        }
    }

    let (code, text) = (
        PimErrorCode::MailboxNotFound,
        format!("Mailbox `{mailbox}` not found"),
    );
    Err(match unknown {
        Some(err) => failed(err).wrap(code, text),
        None => PimError::new(code, text),
    })
}

/// Sends `requests` by batches of [`BATCH_SIZE`], a throttled call, or
/// a `GET` answered 5xx, sent again after the round's longest
/// `Retry-After` (a second by default), up to [`BATCH_RETRIES`] times;
/// the answers in no order.
async fn batch<V: NetIo + TimeIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    mut requests: Vec<MsgraphBatchRequest>,
) -> Result<Vec<MsgraphBatchResponse>> {
    let mut done = Vec::with_capacity(requests.len());

    for attempt in 0..=BATCH_RETRIES {
        let (mut retry, mut wait) = (Vec::new(), 0);

        for chunk in requests.chunks(BATCH_SIZE) {
            let send = async |http, auth: &_, _: &_| msgraph_batch(http, auth, chunk).await;
            let responses = session.run(io, send).await.map_err(failed)?;

            for response in responses.response.responses {
                let Some(request) = chunk.iter().find(|r| r.id == response.id) else {
                    continue;
                };
                let safe = request.method == "GET";
                let server = matches!(response.status, 500 | 502 | 503 | 504);
                let transient = response.status == 429 || (safe && server);

                if attempt < BATCH_RETRIES && transient {
                    wait = wait.max(response.retry_after().unwrap_or(1));
                    retry.push(request.clone());
                } else {
                    done.push(response);
                }
            }
        }

        if retry.is_empty() {
            break;
        }

        let _ = io
            .sleep(Duration::from_secs(wait.min(BATCH_MAX_WAIT)))
            .await;
        requests = retry;
    }

    Ok(done)
}

/// The id of each well-known folder carrying a role, Graph v1.0
/// listing folders without it; a name the mailbox lacks (404) is
/// skipped, any other failure fails, lest a role go missing.
async fn roles<V: NetIo + TimeIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
) -> Result<Vec<(String, PimMailboxRole)>> {
    let user = user_path(&session.user_id).map_err(failed)?;
    let requests = ROLES.iter().map(|(name, _)| MsgraphBatchRequest {
        id: name.to_string(),
        method: String::from("GET"),
        url: format!("/{user}/mailFolders/{name}?$select=id"),
        ..Default::default()
    });
    let mut roles = Vec::new();

    for response in batch(io, session, requests.collect()).await? {
        let Some((name, role)) = ROLES.iter().find(|r| r.0 == response.id) else {
            continue;
        };
        if response.status == 404 {
            continue;
        }

        match response.parse::<MsgraphMailFolder>() {
            Ok(folder) => roles.push((folder.id, role.clone())),
            Err(err) => {
                let text = format!("Cannot resolve the well-known folder `{name}`");
                return Err(context(text, err));
            }
        }
    }

    Ok(roles)
}

/// The messages of `ids` the folder of id `folder` holds, each once in
/// the order given, with its URL, as a batched get of their
/// `parentFolderId` tells, Graph ids naming messages account-wide;
/// beside the error of each other one.
#[allow(clippy::type_complexity)]
async fn found<'a, V: NetIo + TimeIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    folder: &str,
    ids: &[&'a str],
) -> Result<(Vec<(&'a str, String)>, Vec<(Option<String>, PimError)>)> {
    let user = user_path(&session.user_id).map_err(failed)?;
    let (mut asked, mut errors) = (Vec::<(&str, String)>::new(), Vec::new());

    for id in ids {
        if asked.iter().any(|(seen, _)| seen == id) {
            continue;
        }
        match path_segment(id) {
            Ok(segment) => asked.push((*id, format!("/{user}/messages/{segment}"))),
            Err(_) => errors.push(pim_message_missing(id)),
        }
    }

    let gets = asked.iter().enumerate().map(|(index, (_, url))| {
        let url = format!("{url}?$select=id,parentFolderId");
        request(index, "GET", url)
    });
    let answers = batch(io, session, gets.collect()).await?;
    let len = asked.len();
    let mut found = Vec::new();

    for ((id, url), answer) in asked.into_iter().zip(answered(answers, len)) {
        match part(id, answer).map(MsgraphBatchResponse::parse::<MsgraphMessage>) {
            Ok(Ok(message)) if message.parent_folder_id.as_deref() == Some(folder) => {
                found.push((id, url))
            }
            Ok(Ok(_)) => errors.push(pim_message_missing(id)),
            Ok(Err(err)) => {
                let code = PimErrorCode::MessageUnreadable;
                let err = PimError::new(code, err).wrap(code, "Cannot parse the Graph message");
                errors.push((Some(id.to_string()), err));
            }
            Err(err) => errors.push(err),
        }
    }

    Ok((found, errors))
}

/// One batched `method` call per message `found`, at its URL followed
/// by `suffix`, with `body` as JSON when given: how many succeeded,
/// beside `errors` then the error of each other one.
async fn write<V: NetIo + TimeIo>(
    io: Io<V>,
    session: &mut MsgraphSession,
    found: Vec<(&str, String)>,
    mut errors: Vec<(Option<String>, PimError)>,
    method: &str,
    suffix: &str,
    body: Option<Value>,
) -> Result<PimMessagesDone> {
    let json = BTreeMap::from([("Content-Type".into(), "application/json".into())]);
    let calls = found.iter().enumerate().map(|(index, (_, url))| {
        let headers = body.as_ref().map(|_| json.clone()).unwrap_or_default();
        MsgraphBatchRequest {
            headers,
            body: body.clone(),
            ..request(index, method, format!("{url}{suffix}"))
        }
    });
    let answers = batch(io, session, calls.collect()).await?;
    let mut count = 0;

    for ((id, _), answer) in found.iter().zip(answered(answers, found.len())) {
        match part(id, answer) {
            Ok(_) => count += 1,
            Err(err) => errors.push(err),
        }
    }

    Ok(PimMessagesDone { count, errors })
}

impl PimBackend for MsgraphPimConfig {
    type Session = MsgraphSession;
}

impl PimSession for MsgraphSession {
    /// The connections of the HTTP layer, the streams' too.
    fn handles(&self) -> Vec<Handle> {
        self.layer.handles()
    }
}

impl<V: NetIo> PimSessionOpen<V> for MsgraphPimConfig {
    /// Builds the session on `secret` as a bearer token, empty when none
    /// is given, for the owner and the ALPN of the account, no request
    /// sent: a token Graph refuses fails the first request, coded
    /// `secret`.
    async fn session_open(
        &self,
        _io: Io<V>,
        secret: Option<SecretString>,
    ) -> Result<MsgraphSession> {
        let secret = secret.unwrap_or_else(|| SecretString::from(""));
        let auth = format!("Bearer {}", secret.expose_secret());
        let mut session = MsgraphSession::new(SecretString::from(auth));
        session.user_id = self.user_id.clone();
        session.layer.alpn = self.alpn.clone();
        session.profile = self.profile;
        Ok(session)
    }

    /// Nothing: the HTTP layer reconnects itself.
    async fn session_keep(&self, _io: Io<V>, _session: &mut MsgraphSession) -> Result<()> {
        Ok(())
    }

    /// Closes every connection of the HTTP layer, the streams' too.
    async fn session_close(&self, io: Io<V>, mut session: MsgraphSession) -> Result<()> {
        let closed = session.layer.close(io).await;
        closed.map_err(|err| PimError::caused(PimErrorCode::Session, &err))
    }
}

/// Microsoft Graph.
impl PimCapabilities for MsgraphPimConfig {
    const CAPABILITIES: &'static [(C, PimSupport)] = &ROWS;
}

/// Leaves capabilities to the refusal of the contract, so that an enum of
/// backends naming their domain takes the configuration whatever the
/// features.
#[cfg(not(all(feature = "ical", feature = "vcard")))]
macro_rules! unserved {
    ($($capability:path),* $(,)?) => {
        $(impl<V> $capability for MsgraphPimConfig {})*
    };
}

#[cfg(not(feature = "vcard"))]
unserved! {
    io_pim::contact::PimAddressbookCreate<V>,
    io_pim::contact::PimAddressbookDelete<V>,
    io_pim::contact::PimAddressbookList<V>,
    io_pim::contact::PimAddressbookUpdate<V>,
    io_pim::contact::PimCardAdd<V>,
    io_pim::contact::PimCardDelete<V>,
    io_pim::contact::PimCardGet<V>,
    io_pim::contact::PimCardList<V>,
    io_pim::contact::PimCardSearch<V>,
    io_pim::contact::PimCardUpdate<V>,
}

#[cfg(not(feature = "ical"))]
unserved! {
    io_pim::calendar::PimCalendarCreate<V>,
    io_pim::calendar::PimCalendarDelete<V>,
    io_pim::calendar::PimCalendarList<V>,
    io_pim::calendar::PimCalendarUpdate<V>,
    io_pim::calendar::PimEventAdd<V>,
    io_pim::calendar::PimEventDelete<V>,
    io_pim::calendar::PimEventGet<V>,
    io_pim::calendar::PimEventList<V>,
    io_pim::calendar::PimEventSearch<V>,
    io_pim::calendar::PimEventUpdate<V>,
}

impl<V> PimVacationGet<V> for MsgraphPimConfig {}

impl<V> PimVacationSet<V> for MsgraphPimConfig {}

impl<V: NetIo + TimeIo> PimMailboxList<V> for MsgraphPimConfig {
    /// Every folder named by its path, each followed by its children, a
    /// well-known one carrying its role. With `counts`, the unread count
    /// as Graph gives it and the messages counted by a batched `$count`
    /// (`totalItemCount` counts other items too, only its 0 is trusted);
    /// a refused count is an item error, the folder listed uncounted.
    async fn mailbox_list(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMailboxListParams<'_>,
    ) -> Result<PimMailboxes> {
        let counts = params.counts;
        let roles = roles(io, session).await?;
        let folders = folders(io, session, None).await?;
        let user = user_path(&session.user_id).map_err(failed)?;
        let (mut asked, mut requests) = (Vec::new(), Vec::new());

        for (index, (_, folder)) in folders.iter().enumerate() {
            if !counts || folder.total_item_count == Some(0) {
                continue;
            }

            let segment = path_segment(&folder.id).map_err(failed)?;
            asked.push(index);
            requests.push(MsgraphBatchRequest {
                id: index.to_string(),
                method: String::from("GET"),
                url: format!(
                    "/{user}/mailFolders/{segment}/messages?$select=id&$top=1&$count=true"
                ),
                ..Default::default()
            });
        }

        let mut responses = match requests.is_empty() {
            true => Vec::new(),
            false => batch(io, session, requests).await?,
        };
        let mailboxes = folders.into_iter().map(|(name, folder)| PimMailbox {
            role: roles.iter().find(|r| r.0 == folder.id).map(|r| r.1.clone()),
            total: (counts && folder.total_item_count == Some(0)).then_some(0),
            unread: folder.unread_item_count.filter(|_| counts),
            id: folder.id,
            name,
        });
        let mut mailboxes = Vec::from_iter(mailboxes);
        let mut errors = Vec::new();

        for index in asked {
            let id = index.to_string();
            let backend = |text| PimError::new(PimErrorCode::Backend, text);
            let response = responses.iter().position(|r| r.id == id);
            let count = match response.map(|position| responses.swap_remove(position)) {
                Some(response) => response.parse::<MsgraphPage<Value>>().map_err(failed),
                None => Err(backend(
                    "Graph batch answer holds no response for this count",
                )),
            };
            let none = || backend("Graph answered no `@odata.count`");
            let count = count.and_then(|page| page.count.ok_or_else(none));
            let Some(mailbox) = mailboxes.get_mut(index) else {
                continue;
            };

            match count {
                Ok(count) => mailbox.total = Some(count),
                Err(err) => {
                    let text = "Cannot count the messages of the folder";
                    let err = err.wrap(PimErrorCode::MailboxUnreadable, text);
                    errors.push((Some(mailbox.id.clone()), err));
                    mailbox.total = None;
                    mailbox.unread = None;
                }
            }
        }

        Ok(PimMailboxes {
            mailboxes,
            errors,
            aliases: Vec::new(),
        })
    }
}

impl<V: NetIo> PimEnvelopeList<V> for MsgraphPimConfig {
    /// The page of the folder the mailbox names, resolved as `resolve`
    /// does, by `$skip`, read one past it (Graph gives a next link after
    /// an exactly full last page too); without a size, every page. No
    /// total, no size, no `In-Reply-To:`; the attachment mark always
    /// given.
    async fn envelope_list(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimEnvelopeListParams<'_>,
    ) -> Result<PimEnvelopes> {
        let (page, size) = (params.page, params.size);
        let folder = resolve(io, session, params.mailbox).await?;
        let (top, skip) = match size {
            Some(size) => {
                let skip = (page.max(1) - 1).wrapping_mul(size);
                (size.saturating_add(1).min(MESSAGES_MAX_TOP), Some(skip))
            }
            None => (MESSAGES_MAX_TOP, None),
        };
        let params = MsgraphMessageListParams {
            top: Some(top),
            skip,
            select: Some(ENVELOPE_SELECT),
            ..Default::default()
        };
        let list = async |http, auth: &_, user: &_| {
            msgraph_message_list(http, auth, user, Some(&folder), &params, None).await
        };
        let mut listed = session.run(io, list).await.map_err(failed)?.response;

        let (messages, more) = match size {
            Some(size) if top > size => {
                let more = listed.value.len() > size as usize;
                listed.value.truncate(size as usize);
                (listed.value, more)
            }
            Some(_) => (listed.value, listed.next_link.is_some()),
            None => {
                let mut messages = Vec::new();
                loop {
                    messages.append(&mut listed.value);
                    let Some(next) = listed.next_link else {
                        break;
                    };
                    let get = async |http, auth: &_, _: &_| {
                        msgraph_page_get(http, auth, &next, None).await
                    };
                    listed = session.run(io, get).await.map_err(failed)?.response;
                }
                (messages, false)
            }
        };

        Ok(PimEnvelopes {
            envelopes: messages.into_iter().map(msgraph_pim_envelope).collect(),
            more,
            total: None,
            errors: Vec::new(),
        })
    }
}

impl<V: NetIo> PimEnvelopeSearch<V> for MsgraphPimConfig {
    /// The envelopes [`PimEnvelopeList`] reads, those of the messages the
    /// search's filter matches as a KQL `$search`, a lone message id as a
    /// `$filter` on `internetMessageId`, matched as KQL does, not by
    /// substring; without a filter, the listing. Graph refusing `$skip`
    /// and `$orderby` beside `$search`, the links reach one message past
    /// the page, every page without a size, then sorted in the search's
    /// order, the newest first without one, Graph answering by relevance.
    async fn envelope_search(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimEnvelopeSearchParams<'_>,
    ) -> Result<PimEnvelopes> {
        let PimEnvelopeSearchParams {
            mailbox,
            search,
            page,
            size,
            attachment,
        } = *params;
        let Some(filter) = search.filter else {
            let params = PimEnvelopeListParams {
                mailbox,
                page,
                size,
                attachment,
            };
            let mut listed = self.envelope_list(io, session, &params).await?;
            pim_envelopes_sort(&mut listed.envelopes, search.sort);
            return Ok(listed);
        };

        let folder = resolve(io, session, mailbox).await?;
        let (query, odata) = match filter {
            PimSearchFilter::MessageId(id) => {
                let id = id.replace('\'', "''");
                (None, Some(format!("internetMessageId eq '<{id}>'")))
            }
            filter => (Some(format!("\"{}\"", kql(filter)?)), None),
        };
        let window = size.map(|size| {
            let start = (page.max(1) as usize - 1).saturating_mul(size as usize);
            (start, start.saturating_add(size as usize))
        });
        let top = match window {
            Some((_, end)) => u32::try_from(end.saturating_add(1))
                .map_or(MESSAGES_MAX_TOP, |top| top.min(MESSAGES_MAX_TOP)),
            None => MESSAGES_MAX_TOP,
        };
        let params = MsgraphMessageListParams {
            top: Some(top),
            select: Some(ENVELOPE_SELECT),
            search: query.as_deref(),
            filter: odata.as_deref(),
            ..Default::default()
        };
        let list = async |http, auth: &_, user: &_| {
            msgraph_message_list(http, auth, user, Some(&folder), &params, None).await
        };
        let mut listed = session.run(io, list).await.map_err(failed)?.response;
        let mut messages = Vec::new();

        loop {
            messages.append(&mut listed.value);
            if window.is_some_and(|(_, end)| messages.len() > end) {
                break;
            }
            let Some(next) = listed.next_link else {
                break;
            };
            let get = async |http, auth: &_, _: &_| msgraph_page_get(http, auth, &next, None).await;
            listed = session.run(io, get).await.map_err(failed)?.response;
        }

        let (messages, more) = match window {
            Some((start, end)) => {
                let more = messages.len() > end;
                messages.truncate(end);
                (messages.split_off(start.min(messages.len())), more)
            }
            None => (messages, false),
        };
        let mut envelopes = Vec::from_iter(messages.into_iter().map(msgraph_pim_envelope));
        pim_envelopes_sort(&mut envelopes, search.sort);

        Ok(PimEnvelopes {
            envelopes,
            more,
            total: None,
            errors: Vec::new(),
        })
    }
}

impl<V: NetIo> PimMailboxCreate<V> for MsgraphPimConfig {
    /// Creates the folder `name` at the top, then moves it under `parent`,
    /// resolved as listed, when given, io-msgraph creating only top-level
    /// folders; a failed move leaves it at the top, the error says so. A
    /// namesake, even hidden, is `mailbox-duplicate`.
    async fn mailbox_create(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMailboxCreateParams<'_>,
    ) -> Result<PimMailboxCreated> {
        let PimMailboxCreateParams { name, parent } = *params;
        let parent = match parent {
            Some(parent) => Some(resolve(io, session, parent).await?),
            None => None,
        };
        if let Some(parent) = parent.as_deref() {
            let children = children(io, session, Some(parent), Some(name)).await?;
            if children.iter().any(|folder| folder.display_name == name) {
                let mut err = pim_mailbox_duplicate(name, None);
                err.sources
                    .push(format!("Microsoft Graph folder `{parent}` holds `{name}`"));
                return Err(err);
            }
        }

        let folder = MsgraphMailFolder {
            display_name: name.to_string(),
            ..Default::default()
        };
        let create = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_create(http, auth, user, &folder).await
        };
        session.folder_ids.clear();
        let created = match session.run(io, create).await {
            Ok(created) => created.response,
            Err(err)
                if parent.is_none()
                    && err.api().is_some_and(|api| {
                        api.status == 409 && api.code == "ErrorFolderExists"
                    }) =>
            {
                return Err(pim_mailbox_duplicate(name, Some(&err)));
            }
            Err(err) => return Err(failed(err)),
        };

        let Some(parent) = parent else {
            return Ok(PimMailboxCreated {
                id: Some(created.id),
                name: name.to_string(),
            });
        };

        let id = created.id.as_str();
        let moved = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_move(http, auth, user, id, &parent).await
        };
        match session.run(io, moved).await {
            Ok(moved) => Ok(PimMailboxCreated {
                id: Some(moved.response.id),
                name: name.to_string(),
            }),
            Err(err) => Err(context(
                format!("Folder `{name}` created at the top, not moved under `{parent}`"),
                err,
            )),
        }
    }
}

impl<V: NetIo> PimMailboxRename<V> for MsgraphPimConfig {
    /// Renames the folder, resolved as listed, its parent and id kept.
    async fn mailbox_rename(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMailboxRenameParams<'_>,
    ) -> Result<PimMailboxRenamed> {
        let PimMailboxRenameParams { mailbox, name } = *params;
        let id = resolve(io, session, mailbox).await?;
        let folder = MsgraphMailFolder {
            display_name: name.to_string(),
            ..Default::default()
        };
        let update = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_update(http, auth, user, &id, &folder).await
        };
        session.folder_ids.clear();
        session.run(io, update).await.map_err(failed)?;
        Ok(PimMailboxRenamed {
            id: Some(id),
            name: name.to_string(),
        })
    }
}

impl<V: NetIo> PimMailboxDelete<V> for MsgraphPimConfig {
    /// Deletes the folder, resolved as listed, with the messages and the
    /// folders it holds.
    async fn mailbox_delete(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMailboxDeleteParams<'_>,
    ) -> Result<PimMailboxDeleted> {
        let id = resolve(io, session, params.mailbox).await?;
        let delete = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_delete(http, auth, user, &id).await
        };
        session.folder_ids.clear();
        session.run(io, delete).await.map_err(failed)?;
        Ok(PimMailboxDeleted { id })
    }
}

impl<V: NetIo> PimMessageGet<V> for MsgraphPimConfig {
    /// A plain get of the message's folder and flags, which must be the
    /// folder, by id else resolved as listed, Graph ids naming messages
    /// account-wide; then its MIME form (`$value`). With `seen`, `isRead`
    /// patched on.
    async fn message_get(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMessageGetParams<'_>,
    ) -> Result<PimMessage> {
        let PimMessageGetParams { mailbox, id, seen } = *params;
        let select = Some("id,parentFolderId,isRead,isDraft,importance,flag,categories");
        let get = async |http, auth: &_, user: &_| {
            msgraph_message_get(http, auth, user, id, select, None).await
        };
        let message = session.run(io, get).await;
        let message = message.map_err(|err| unread(id, err))?.response;
        let folder = message.parent_folder_id.as_deref();
        if folder != Some(mailbox) && folder != Some(&*resolve(io, session, mailbox).await?) {
            let text = format!("Message `{id}` not found in `{mailbox}`");
            return Err(PimError::new(PimErrorCode::MessageNotFound, text));
        }

        let get =
            async |http, auth: &_, user: &_| msgraph_message_get_raw(http, auth, user, id).await;
        let raw = session.run(io, get).await;
        let raw = raw.map_err(|err| unread(id, err))?.response;
        let mut flags = flags(&message);

        if seen {
            let seen = [PimFlag::from_iana(PimFlagIana::Seen)];
            let patch = patch(&seen, PimFlagOp::Add);
            let update = async |http, auth: &_, user: &_| {
                msgraph_message_update(http, auth, user, id, &patch).await
            };
            session.run(io, update).await.map_err(failed)?;
            flags.extend(seen);
        }

        let flags = pim_flags(flags);
        Ok(PimMessage { raw, flags })
    }
}

impl<V: NetIo> PimSubmit<V> for MsgraphPimConfig {
    /// Sends the message (`sendMail`, MIME form), Graph filing it in Sent
    /// Items itself; no id given, Graph naming none.
    async fn submit(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimSubmitParams<'_>,
    ) -> Result<PimSubmitOutput> {
        let message = params.message;
        let send = async |http, auth: &_, user: &_| {
            msgraph_mail_send_mime(http, auth, user, message).await
        };
        session.run(io, send).await.map_err(failed)?;
        Ok(PimSubmitOutput::default())
    }
}

impl<V> PimMessageAdd<V> for MsgraphPimConfig {
    /// Refused: Graph adds no message, one it creates staying a draft.
    async fn message_add(
        &self,
        _io: Io<V>,
        _session: &mut MsgraphSession,
        _params: &PimMessageAddParams<'_>,
    ) -> Result<PimMessageAdded> {
        Err(PimError::new(
            PimErrorCode::Backend,
            "Microsoft Graph does not support adding messages",
        ))
    }

    /// Nothing, any mailbox asked: [`PimSubmit::submit`] had Graph file the
    /// copy in Sent Items already. No request sent, no id given.
    async fn message_file(
        &self,
        _io: Io<V>,
        _session: &mut MsgraphSession,
        _params: &PimMessageFileParams<'_>,
    ) -> Result<PimMessageAdded> {
        Ok(PimMessageAdded::default())
    }
}

impl<V: NetIo + TimeIo> PimFlagWrite<V> for MsgraphPimConfig {
    /// Patches the patch of `flags` on the messages of `ids` the folder,
    /// resolved as listed, holds, as `found` finds them; one batched
    /// `PATCH` each, none for an empty patch. A message Graph could not
    /// answer is an item error. Each flag is spelled as given.
    async fn flag_write(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimFlagWriteParams<'_>,
    ) -> Result<PimFlagged> {
        let PimFlagWriteParams {
            mailbox,
            ids,
            flags,
            op,
        } = *params;
        let folder = resolve(io, session, mailbox).await?;
        let (found, errors) = found(io, session, &folder, ids).await?;
        let spellings = pim_flag_spellings(flags);
        let patch = patch(flags, op);
        if patch == MsgraphMessage::default() {
            let count = found.len();
            return Ok(PimFlagged {
                count,
                errors,
                spellings,
            });
        }

        let text = "Cannot serialize the message patch";
        let body = serde_json::to_value(&patch);
        let body = body.map_err(|err| backend(err).wrap(PimErrorCode::Backend, text))?;
        let done = write(io, session, found, errors, "PATCH", "", Some(body)).await?;
        let (count, errors) = (done.count, done.errors);
        Ok(PimFlagged {
            count,
            errors,
            spellings,
        })
    }
}

impl<V: NetIo + TimeIo> PimMessageCopy<V> for MsgraphPimConfig {
    /// Copies the messages of `ids` the folder `from` holds, as `found`
    /// finds them, into the folder `to`, both resolved as listed, one
    /// batched `copy` each.
    async fn message_copy(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMessageCopyParams<'_>,
    ) -> Result<PimMessagesDone> {
        let PimMessageCopyParams { from, to, ids } = *params;
        let from = resolve(io, session, from).await?;
        let to = resolve(io, session, to).await?;
        let (found, errors) = found(io, session, &from, ids).await?;
        let body = json!({ "destinationId": to });
        write(io, session, found, errors, "POST", "/copy", Some(body)).await
    }
}

impl<V: NetIo + TimeIo> PimMessageMove<V> for MsgraphPimConfig {
    /// Moves the messages of `ids` the folder `from` holds, as `found`
    /// finds them, into the folder `to`, both resolved as listed, one
    /// batched `move` each; into `from` itself, they stay.
    async fn message_move(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimMessageCopyParams<'_>,
    ) -> Result<PimMessagesDone> {
        let PimMessageCopyParams { from, to, ids } = *params;
        let from = resolve(io, session, from).await?;
        let to = resolve(io, session, to).await?;
        let (found, errors) = found(io, session, &from, ids).await?;
        if from == to {
            let count = found.len();
            return Ok(PimMessagesDone { count, errors });
        }

        let body = json!({ "destinationId": to });
        write(io, session, found, errors, "POST", "/move", Some(body)).await
    }
}

impl<V: NetIo + TimeIo> PimMessageTrash<V> for MsgraphPimConfig {
    /// The well-known Deleted Items folder, `None` when Graph knows none.
    async fn mailbox_trash(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
    ) -> Result<Option<String>> {
        Ok(folder_id(io, session, "deleteditems").await?.ok())
    }

    /// The folder `mailbox` names, as listed.
    async fn mailbox_resolve(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        mailbox: &str,
    ) -> Result<String> {
        resolve(io, session, mailbox).await
    }

    /// Deletes for good the messages of `ids` the folder holds, as
    /// `found` finds them, one batched `DELETE` each.
    async fn message_expunge(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        mailbox: &str,
        ids: &[&str],
    ) -> Result<PimMessagesDeleted> {
        let (found, errors) = found(io, session, mailbox, ids).await?;
        let done = write(io, session, found, errors, "DELETE", "", None).await?;
        Ok(PimMessagesDeleted {
            deletion: PimDeletion::Removed,
            count: done.count,
            errors: done.errors,
        })
    }
}

/// The message fields a flag write patches: on a set, the read state, the
/// follow-up flag, the importance (high or normal) and the categories,
/// the custom keywords; on an add or a removal, those of `\Seen`,
/// `\Flagged` and `$Important` only.
fn patch(flags: &[PimFlag], op: PimFlagOp) -> MsgraphMessage {
    let has = |iana| flags.iter().any(|flag| flag.iana == Some(iana));
    let followup = |flagged| MsgraphFollowupFlag {
        flag_status: Some(match flagged {
            true => MsgraphFlagStatus::Flagged,
            false => MsgraphFlagStatus::NotFlagged,
        }),
    };
    let importance = |important| match important {
        true => MsgraphImportance::High,
        false => MsgraphImportance::Normal,
    };
    let mut patch = MsgraphMessage::default();

    if op == PimFlagOp::Set {
        patch.is_read = Some(has(PimFlagIana::Seen));
        patch.flag = Some(followup(has(PimFlagIana::Flagged)));
        patch.importance = Some(importance(has(PimFlagIana::Important)));
        let custom = flags.iter().filter(|flag| flag.iana.is_none());
        patch.categories = MsgraphField::Set(custom.map(|flag| flag.raw.clone()).collect());
        return patch;
    }

    let on = op == PimFlagOp::Add;
    if has(PimFlagIana::Seen) {
        patch.is_read = Some(on);
    }
    if has(PimFlagIana::Flagged) {
        patch.flag = Some(followup(on));
    }
    if has(PimFlagIana::Important) {
        patch.importance = Some(importance(on));
    }
    patch
}

/// The batched call `method` at `url`, under the id `index`.
fn request(index: usize, method: &str, url: String) -> MsgraphBatchRequest {
    MsgraphBatchRequest {
        id: index.to_string(),
        method: method.to_string(),
        url,
        ..Default::default()
    }
}

/// The answers of a batch in the order of its requests, each answered
/// under its index, `None` for one the batch left out.
fn answered(answers: Vec<MsgraphBatchResponse>, len: usize) -> Vec<Option<MsgraphBatchResponse>> {
    let mut slots = Vec::from_iter((0..len).map(|_| None));
    for answer in answers {
        let index = answer.id.parse::<usize>().ok();
        if let Some(slot) = index.and_then(|index| slots.get_mut(index)) {
            *slot = Some(answer);
        }
    }
    slots
}

/// The 2xx answer of the message `id` to a batched call, else its item
/// error: none given; not found on a 404 or a 400
/// `ErrorInvalidIdMalformed`; else coded as [`refusal`] codes it, its
/// status and Graph's code as sources.
fn part(
    id: &str,
    answer: Option<MsgraphBatchResponse>,
) -> core::result::Result<MsgraphBatchResponse, (Option<String>, PimError)> {
    let Some(answer) = answer else {
        let text = "Graph batch answer holds no response for this message";
        return Err((Some(id.to_string()), backend(text)));
    };
    let status = answer.status;
    if (200..300).contains(&status) {
        return Ok(answer);
    }
    let api = match answer.parse::<Value>() {
        Err(MsgraphSendError::Api(api)) => *api,
        _ => MsgraphApiError {
            status,
            ..Default::default()
        },
    };
    let unknown = status == 404 || (status == 400 && api.code == "ErrorInvalidIdMalformed");
    let code = match unknown {
        true => PimErrorCode::MessageNotFound,
        false => refusal(&api).unwrap_or(PimErrorCode::Backend),
    };
    let text = match api.message.is_empty() {
        true => format!("Graph refused the message with status {status}"),
        false => format!(
            "Graph refused the message: {}",
            pim_text_sanitize(&api.message)
        ),
    };
    let mut err = PimError::new(code, text);
    err.sources.push(format!("HTTP {status}"));
    if !api.code.is_empty() {
        err.sources.push(pim_text_sanitize(&api.code));
    }
    Err((Some(id.to_string()), err))
}

/// The KQL of a search filter, every combination parenthesized; an
/// instant, a flag and a message id beside other clauses refused.
fn kql(filter: &PimSearchFilter) -> Result<String> {
    use PimSearchFilter as Q;

    let kql = match filter {
        Q::And(left, right) => format!("({}) AND ({})", kql(left)?, kql(right)?),
        Q::Or(left, right) => format!("({}) OR ({})", kql(left)?, kql(right)?),
        Q::Not(inner) => format!("NOT ({})", kql(inner)?),
        Q::Date(PimSearchDay { day: date, .. }) => format!("sent:{}", date.format("%Y-%m-%d")),
        Q::AfterDate(PimSearchDay { day: date, .. }) => format!("sent>{}", date.format("%Y-%m-%d")),
        Q::BeforeDate(PimSearchDay { day: date, .. }) => {
            format!("sent<{}", date.format("%Y-%m-%d"))
        }
        Q::AfterInstant(_) | Q::BeforeInstant(_) => {
            return Err(pim_search_unsupported(filter, GRAPH_DAYS));
        }
        Q::From(pattern) => format!("from:{}", value_kql(pattern)),
        Q::To(pattern) => format!("to:{}", value_kql(pattern)),
        Q::Cc(pattern) => format!("cc:{}", value_kql(pattern)),
        Q::Bcc(pattern) => format!("bcc:{}", value_kql(pattern)),
        Q::Address(pattern) => format!("participants:{}", value_kql(pattern)),
        Q::Subject(pattern) => format!("subject:{}", value_kql(pattern)),
        Q::Body(pattern) => format!("body:{}", value_kql(pattern)),
        Q::Text(pattern) => value_kql(pattern),
        Q::Attachment => String::from("hasAttachments:true"),
        Q::Flag(_) => {
            let reason = "Microsoft Graph search has no flag property; use `himalaya msgraph messages list --filter`";
            return Err(pim_search_unsupported(filter, reason));
        }
        Q::MessageId(_) => {
            let reason = "Microsoft Graph matches a Message-ID through `$filter` alone, which takes no other clause beside it";
            return Err(pim_search_unsupported(filter, reason));
        }
    };
    Ok(kql)
}

/// A text as KQL, a `"` dropped: a phrase one quoted string, a prefix
/// quoted with its `*`, any other word an escaped quoted phrase, so KQL
/// syntax (`OR`, `x:y`, `alpha*`) matches as a word.
fn value_kql(text: &PimSearchText) -> String {
    let quote = |word: &str, star: &str| format!("\\\"{}{star}\\\"", word.replace('"', ""));

    if text.phrase {
        return quote(&text.text, "");
    }
    if text.prefix {
        return quote(&text.text, "*");
    }

    let words = Vec::from_iter(text.text.split_whitespace().map(|word| quote(word, "")));
    match words.as_slice() {
        [word] => word.clone(),
        words => format!("({})", words.join(" ")),
    }
}

/// A failure Graph gave no reason for, under `backend`.
fn backend(text: impl ToString) -> PimError {
    PimError::new(PimErrorCode::Backend, text)
}

/// The flags of a message's read and draft states, its follow-up flag,
/// its importance and its categories.
fn flags(message: &MsgraphMessage) -> Vec<PimFlag> {
    let flagged = message.flag.as_ref().and_then(|flag| flag.flag_status);
    let flagged = flagged == Some(MsgraphFlagStatus::Flagged);
    let important = message.importance == Some(MsgraphImportance::High);
    let marks = [
        (message.is_read == Some(true), PimFlagIana::Seen),
        (flagged, PimFlagIana::Flagged),
        (important, PimFlagIana::Important),
        (message.is_draft == Some(true), PimFlagIana::Draft),
    ];
    let marks = marks.into_iter().filter(|mark| mark.0);
    let marks = marks.map(|mark| PimFlag::from_iana(mark.1));
    let categories = message.categories.as_option().into_iter().flatten();
    pim_flags(marks.chain(categories.map(PimFlag::from_raw)))
}

/// The envelope of a listed message, its flags as `flags` reads them,
/// the dates as RFC 3339, the sent one first.
pub fn msgraph_pim_envelope(message: MsgraphMessage) -> PimEnvelope {
    let flags = flags(&message);
    let address = |recipient: MsgraphRecipient| PimAddress {
        name: recipient.email_address.name,
        email: recipient.email_address.address.unwrap_or_default(),
    };
    let date = |raw: Option<String>| DateTime::parse_from_rfc3339(raw?.trim()).ok();
    let to = message.to_recipients.into_option().unwrap_or_default();
    let message_id = message.internet_message_id.as_deref();

    PimEnvelope {
        message_id: message_id.and_then(pim_message_id),
        in_reply_to: Vec::new(),
        flags,
        subject: message.subject,
        from: message.from.into_iter().map(address).collect(),
        to: to.into_iter().map(address).collect(),
        date: date(message.sent_date_time).or_else(|| date(message.received_date_time)),
        size: None,
        has_attachment: message.has_attachments,
        id: message.id,
    }
}

/// The code of what Graph refused: a token refused (401) `secret`, so that
/// the caller forgets it; a quota (`ErrorQuotaExceeded`, or a 507)
/// whatever the status, then a throttling 429, then a 403.
fn refusal(err: &MsgraphApiError) -> Option<PimErrorCode> {
    match (err.status, err.code.as_str()) {
        (401, _) => Some(PimErrorCode::Secret),
        (_, "ErrorQuotaExceeded") | (507, _) => Some(PimErrorCode::QuotaExceeded),
        (429, _) => Some(PimErrorCode::RateLimited),
        (403, _) => Some(PimErrorCode::PermissionDenied),
        _ => None,
    }
}

/// A request that failed, coded by Graph's refusal, else `backend`, its
/// causes kept.
fn failed(err: MsgraphSendError) -> PimError {
    PimError::caused(MsgraphPimConfig::error_code(&err), &err as &dyn Error)
}

/// Whether a request naming one resource found none: a 404, or the 400
/// Graph answers an id that cannot name one (`ErrorInvalidIdMalformed`).
fn is_missing(err: &MsgraphSendError) -> bool {
    err.api().is_some_and(|api| match api.status {
        404 => true,
        400 => api.code == "ErrorInvalidIdMalformed",
        _ => false,
    })
}

/// The failure of a request reading the message `id`: not found, Graph's
/// answer kept as sources, when Graph knows no such message (404, or 400
/// `ErrorInvalidIdMalformed`), else as [`failed`] codes it.
fn unread(id: &str, err: MsgraphSendError) -> PimError {
    if !is_missing(&err) {
        return failed(err);
    }

    let text = format!("Message `{id}` not found");
    PimError::wrapped(PimErrorCode::MessageNotFound, text, &err as &dyn Error)
}

/// A failure worded `text`, the request that failed and its causes as
/// sources, coded as [`failed`] codes it.
fn context(text: impl ToString, err: MsgraphSendError) -> PimError {
    let err = failed(err);
    let code = err.code;
    err.wrap(code, text)
}

/// How many rows `domains` hold together.
const fn row_count(domains: &[&[(C, PimSupport)]]) -> usize {
    let mut count = 0;
    let mut domain = 0;
    while domain < domains.len() {
        count += domains[domain].len();
        domain += 1;
    }
    count
}

/// The rows of `domains`, in their order, `N` being their count.
const fn row_list<const N: usize>(domains: &[&[(C, PimSupport)]]) -> [(C, PimSupport); N] {
    let mut rows = [(C::MailboxList, Full); N];
    let mut at = 0;
    let mut domain = 0;
    while domain < domains.len() {
        let mut row = 0;
        while row < domains[domain].len() {
            rows[at] = domains[domain][row];
            at += 1;
            row += 1;
        }
        domain += 1;
    }
    rows
}

#[cfg(test)]
mod tests {
    use alloc::{boxed::Box, string::String, vec, vec::Vec};

    use chrono::{DateTime, NaiveDate};
    use io_free::buffer::Handle;
    use io_pim::{
        mail::{
            envelope::{PimEnvelopeList, PimEnvelopeListParams},
            flag::{PimFlag, PimFlagOp},
            message::{
                PimMessageAdd, PimMessageAddParams, PimMessageFileParams, PimSubmit,
                PimSubmitOutput, PimSubmitParams,
            },
            search::{PimSearchDay, PimSearchFilter, PimSearchText},
        },
        session::{PimSession, PimSessionOpen},
    };
    use secrecy::SecretString;
    use serde_json::{Value, json};

    use crate::{
        pim::{
            hand::{IO, backend, hand, hand_connects, http, ok},
            *,
        },
        v1::{client::MsgraphSession, rest::batch::MsgraphBatchResponse, send::MsgraphApiError},
    };

    /// Whether `written` holds the `Authorization` header `value`, the
    /// case of the whole line ignored.
    fn authorizes(written: &str, value: &str) -> bool {
        let header = format!("authorization: {value}\r\n").to_ascii_lowercase();
        written.to_ascii_lowercase().contains(&header)
    }

    /// A folder id, which a mailbox shaped like one resolves to first.
    const FOLDER: &str = "AAMkAGI2THVSAAA0000000000000000000=";

    /// Renames the folder [`FOLDER`] on `session`, Graph answering `reads`
    /// (its get, then its update): the rename and what was written. The
    /// probe of the reused connection is off, each read answering a
    /// request.
    fn rename(
        config: &MsgraphPimConfig,
        session: &mut MsgraphSession,
        reads: &[Vec<u8>],
    ) -> (Result<PimMailboxRenamed>, String) {
        session.layer.probe = false;
        let params = PimMailboxRenameParams {
            mailbox: FOLDER,
            name: "Work",
        };
        hand(reads, config.mailbox_rename(IO, session, &params))
    }

    /// The answers of a rename: the folder, then the folder renamed.
    fn renamed() -> [Vec<u8>; 2] {
        let folder = json!({ "id": FOLDER, "displayName": "Work" });
        [ok(json!({ "id": FOLDER })), ok(folder)]
    }

    /// Resolves `mailbox` on `session`, Graph answering `reads`: the
    /// folder id, else the code of the refusal.
    fn resolved(
        session: &mut MsgraphSession,
        reads: &[Vec<u8>],
        mailbox: &str,
    ) -> core::result::Result<String, &'static str> {
        let (config, _) = backend();
        let (id, _) = hand(reads, config.mailbox_resolve(IO, session, mailbox));
        id.map_err(|err| err.code.name())
    }

    /// The top folders: `Work` alone, of id `f1`.
    fn top() -> Vec<u8> {
        ok(json!({ "value": [{ "id": "f1", "displayName": "Work" }] }))
    }

    /// A name resolved is asked once on a session, one Graph knows no
    /// folder by asked again.
    #[test]
    fn a_session_resolves_each_name_once() {
        let (_, mut session) = backend();
        let work = Ok(String::from("f1"));
        assert_eq!(work, resolved(&mut session, &[top()], "Work"));
        assert_eq!(work, resolved(&mut session, &[], "Work"));
        for _ in 0..2 {
            let missing = resolved(&mut session, &[top()], "New");
            assert_eq!(Err("mailbox-not-found"), missing);
        }
    }

    /// A folder created, renamed or deleted on the session has each name
    /// asked again.
    #[test]
    fn a_folder_write_forgets_the_names_resolved() {
        let (config, mut session) = backend();
        let folder = || ok(json!({ "id": "f1", "displayName": "Work" }));
        let work = Ok(String::from("f1"));
        assert_eq!(work, resolved(&mut session, &[top()], "Work"));

        let create = PimMailboxCreateParams {
            name: "New",
            parent: None,
        };
        let run = config.mailbox_create(IO, &mut session, &create);
        assert!(hand(&[folder()], run).0.is_ok());
        assert_eq!(work, resolved(&mut session, &[top()], "Work"));

        let rename = PimMailboxRenameParams {
            mailbox: "Work",
            name: "Job",
        };
        let run = config.mailbox_rename(IO, &mut session, &rename);
        assert!(hand(&[folder()], run).0.is_ok());
        assert_eq!(work, resolved(&mut session, &[top()], "Work"));

        let delete = PimMailboxDeleteParams { mailbox: "Work" };
        let run = config.mailbox_delete(IO, &mut session, &delete);
        assert!(hand(&[http("204 No Content", json!({}))], run).0.is_ok());
        assert_eq!(work, resolved(&mut session, &[top()], "Work"));
    }

    /// Every request on the session opened connects with the profile of
    /// the configuration.
    #[test]
    fn a_session_connects_with_the_profile_of_the_configuration() {
        let (mut config, _) = backend();
        config.profile = NetProfile(7);

        let secret = Some(SecretString::from("t"));
        let (opened, _, connects) = hand_connects(&[], config.session_open(IO, secret));
        let mut session = opened.unwrap();
        assert!(connects.is_empty());

        session.layer.probe = false;
        let params = PimMailboxRenameParams {
            mailbox: FOLDER,
            name: "Work",
        };
        let run = config.mailbox_rename(IO, &mut session, &params);
        let (got, _, connects) = hand_connects(&renamed(), run);
        assert_eq!(Some(FOLDER), got.unwrap().id.as_deref());
        assert_eq!([NetProfile(7)], connects.as_slice());
    }

    /// A session opens on the token given in clear, sent as a bearer
    /// credential, with the owner and the ALPN of the account, no request
    /// sent.
    #[test]
    fn a_session_opens_on_the_token_as_a_bearer_credential() {
        let (mut config, _) = backend();
        config.user_id = String::from("a@x.org");
        config.alpn = vec![String::from("http/1.1")];

        let secret = Some(SecretString::from("t"));
        let (opened, written) = hand(&[], config.session_open(IO, secret));
        let mut session = opened.unwrap();
        assert!(written.is_empty(), "{written}");
        assert_eq!("a@x.org", session.user_id);
        assert_eq!(vec![String::from("http/1.1")], session.layer.alpn);

        let (got, written) = rename(&config, &mut session, &renamed());
        assert_eq!(Some(FOLDER), got.unwrap().id.as_deref());
        assert!(written.contains("/users/a@x.org/mailFolders/"), "{written}");
        assert!(authorizes(&written, "Bearer t"), "{written}");
    }

    /// No secret given opens a session on an empty token, which Graph
    /// refuses at the first request.
    #[test]
    fn a_session_opens_without_a_secret_on_an_empty_token() {
        let (config, _) = backend();
        let (opened, _) = hand(&[], config.session_open(IO, None));
        let mut session = opened.unwrap();
        let (_, written) = rename(&config, &mut session, &renamed());
        assert!(authorizes(&written, "Bearer "), "{written}");
    }

    /// A token Graph refuses (HTTP 401) fails the request coded `secret`,
    /// so that the caller forgets it.
    #[test]
    fn a_request_refused_with_401_is_coded_secret() {
        let body = json!({
            "error": { "code": "InvalidAuthenticationToken", "message": "Expired" },
        });
        let (config, mut session) = backend();
        let response = http("401 Unauthorized", body);
        let (got, _) = rename(&config, &mut session, &[response]);
        match got {
            Ok(_) => panic!("expected a refusal"),
            Err(err) => assert_eq!("secret", err.code.name()),
        }
    }

    /// Closing a session closes the connections its HTTP layer holds.
    #[test]
    fn a_session_closes_its_connections() {
        let (config, mut session) = backend();
        let (got, _) = rename(&config, &mut session, &renamed());
        assert!(got.is_ok());
        assert_eq!(vec![Handle(0)], session.handles());
        let (closed, written) = hand(&[], config.session_close(IO, session));
        assert!(closed.is_ok());
        assert_eq!("<close>\r\n", written);
    }

    /// A submission sends the message in its MIME form and names no id,
    /// Graph naming none.
    #[test]
    fn a_submission_names_no_id() {
        let (config, mut session) = backend();
        let accepted = b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n".to_vec();
        let params = PimSubmitParams {
            message: b"Subject: hi\r\n\r\nhi\r\n",
        };
        let (sent, written) = hand(&[accepted], config.submit(IO, &mut session, &params));
        assert_eq!(None, sent.unwrap().id);
        assert!(written.contains("/sendMail "), "{written}");
    }

    /// The copy of a message sent is filed by Graph itself: filing it
    /// answers without a request, whatever the mailbox, no id given.
    #[test]
    fn filing_a_sent_copy_sends_no_request() {
        let (config, mut session) = backend();
        let sent = PimSubmitOutput::default();
        let params = PimMessageFileParams {
            add: PimMessageAddParams {
                mailbox: "Archive",
                message: b"Subject: hi\r\n\r\nhi\r\n",
                flags: &[PimFlag::from_raw("\\Seen")],
            },
            sent: &sent,
        };
        let (filed, written) = hand(&[], config.message_file(IO, &mut session, &params));
        assert_eq!(None, filed.unwrap().id);
        assert!(written.is_empty(), "{written}");
    }

    /// Graph adds no message, one it creates staying a draft: an addition
    /// is refused without a request.
    #[test]
    fn adding_a_message_is_refused() {
        let (config, mut session) = backend();
        let params = PimMessageAddParams {
            mailbox: "sentitems",
            message: b"Subject: hi\r\n\r\nhi\r\n",
            flags: &[],
        };
        let (added, written) = hand(&[], config.message_add(IO, &mut session, &params));
        match added {
            Ok(_) => panic!("expected a refusal"),
            Err(err) => assert_eq!(
                (
                    "backend",
                    "Microsoft Graph does not support adding messages"
                ),
                (err.code.name(), err.text.as_str())
            ),
        }
        assert!(written.is_empty(), "{written}");
    }

    fn list(page: u32, size: u32, messages: Value) -> (PimEnvelopes, String) {
        let responses = [
            ok(json!({ "id": FOLDER })),
            ok(json!({ "value": messages })),
        ];
        let (config, mut session) = backend();
        let params = PimEnvelopeListParams {
            mailbox: FOLDER,
            page,
            size: Some(size),
            attachment: false,
        };
        let run = config.envelope_list(IO, &mut session, &params);
        let (listed, sent) = hand(&responses, run);
        let Ok(listed) = listed else {
            panic!("the envelopes were not listed");
        };
        (listed, sent)
    }

    #[test]
    fn a_page_reads_one_past_it_to_tell_whether_one_follows() {
        let messages = json!([{ "id": "1" }, { "id": "2" }, { "id": "3" }]);
        let (listed, sent) = list(2, 2, messages);
        assert!(sent.contains("?%24top=3&%24skip=2&"), "{sent}");
        let ids = Vec::from_iter(listed.envelopes.iter().map(|e| e.id.as_str()));
        assert_eq!((vec!["1", "2"], true), (ids, listed.more));
    }

    /// v3 bug kept: `$skip` multiplies with a wrap, so a huge page reads
    /// from the start again.
    #[test]
    fn a_huge_page_wraps_its_skip_around() {
        let (listed, sent) = list((1 << 30) + 1, 4, json!([]));
        assert!(sent.contains("?%24top=5&%24skip=0&"), "{sent}");
        assert!(listed.envelopes.is_empty() && !listed.more);
    }

    fn word(text: &str) -> PimSearchText {
        PimSearchText {
            text: String::from(text),
            phrase: false,
            prefix: false,
        }
    }

    fn day() -> PimSearchDay {
        let day = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        PimSearchDay {
            day,
            start: 0,
            end: 0,
        }
    }

    /// Every combination is parenthesized and every word quoted escaped,
    /// so KQL syntax in a pattern matches as a word.
    #[test]
    fn a_search_lowers_to_kql_each_word_quoted() {
        use PimSearchFilter as Q;

        let kql = |filter: &Q| kql(filter).unwrap();
        let from = || Box::new(Q::From(word("bob")));
        let either = Q::Or(from(), Box::new(Q::Not(Box::new(Q::Attachment))));
        let either_kql = "(from:\\\"bob\\\") OR (NOT (hasAttachments:true))";
        assert_eq!(either_kql, kql(&either));
        let both = Q::And(from(), Box::new(Q::AfterDate(day())));
        assert_eq!("(from:\\\"bob\\\") AND (sent>2026-11-24)", kql(&both));
        assert_eq!("sent:2026-11-24", kql(&Q::Date(day())));
        assert_eq!("sent<2026-11-24", kql(&Q::BeforeDate(day())));

        let words = Q::Address(word("a:b OR \"c\""));
        let words_kql = "participants:(\\\"a:b\\\" \\\"OR\\\" \\\"c\\\")";
        assert_eq!(words_kql, kql(&words));
        let phrase = PimSearchText {
            phrase: true,
            ..word("hi there")
        };
        assert_eq!("subject:\\\"hi there\\\"", kql(&Q::Subject(phrase)));
        let prefix = PimSearchText {
            prefix: true,
            ..word("bo")
        };
        assert_eq!("\\\"bo*\\\"", kql(&Q::Text(prefix)));
    }

    #[test]
    fn an_instant_a_flag_and_a_message_id_are_refused_in_kql() {
        use PimSearchFilter as Q;

        let refused = |filter: &Q| match kql(filter) {
            Ok(kql) => panic!("expected a refusal, got {kql}"),
            Err(err) => (err.code.name(), err.text),
        };
        let at = DateTime::parse_from_rfc3339("2026-11-24T12:00:00Z").unwrap();
        let (code, text) = refused(&Q::AfterInstant(at));
        assert_eq!("search-unsupported", code);
        assert!(text.ends_with(GRAPH_DAYS), "{text}");
        let flag = Q::Flag(PimFlag::from_raw("\\Seen"));
        let (_, text) = refused(&Q::And(Box::new(Q::Attachment), Box::new(flag)));
        let reason = "Microsoft Graph search has no flag property; use `himalaya \
            msgraph messages list --filter`";
        assert!(text.ends_with(reason), "{text}");
        let (_, text) = refused(&Q::Not(Box::new(Q::MessageId(String::from("a@x")))));
        assert!(
            text.ends_with("which takes no other clause beside it"),
            "{text}"
        );
    }

    /// A build without `ical` declares no calendar and refuses one.
    #[cfg(not(feature = "ical"))]
    #[test]
    fn calendars_are_refused_without_their_feature() {
        use io_pim::{calendar::PimCalendarList, collection::PimCollectionListParams};

        let (config, mut session) = backend();
        let list = config.calendar_list(IO, &mut session, &PimCollectionListParams);
        let (listed, written) = hand(&[], list);
        assert_eq!("unsupported", listed.unwrap_err().code.name());
        assert_eq!("", written);

        let rows = MsgraphPimConfig::CAPABILITIES;
        assert!(!rows.iter().any(|(row, _)| matches!(row, C::CalendarList)));
    }

    fn patch(flags: &[&str], op: PimFlagOp) -> Value {
        let flags = Vec::from_iter(flags.iter().map(|flag| PimFlag::from_raw(*flag)));
        serde_json::to_value(super::patch(&flags, op)).unwrap()
    }

    /// An add or a remove writes the properties of its flags only, the
    /// others dropped; a set writes every property, the keywords as
    /// categories.
    #[test]
    fn a_flag_write_patches_read_flag_importance_and_categories() {
        let added = patch(&["\\Seen", "$Important", "\\Draft", "Work"], PimFlagOp::Add);
        assert_eq!(json!({ "isRead": true, "importance": "high" }), added);
        let removed = patch(&["\\Flagged"], PimFlagOp::Remove);
        assert_eq!(json!({ "flag": { "flagStatus": "notFlagged" } }), removed);
        let set = patch(&["\\Flagged", "Work"], PimFlagOp::Set);
        let set_json = json!({
            "isRead": false,
            "flag": { "flagStatus": "flagged" },
            "importance": "normal",
            "categories": ["Work"],
        });
        assert_eq!(set_json, set);
    }

    #[test]
    fn an_envelope_reads_states_categories_and_the_sent_date_first() {
        let message = json!({
            "id": "m1",
            "subject": "Hi",
            "isRead": true,
            "isDraft": true,
            "importance": "high",
            "flag": { "flagStatus": "complete" },
            "categories": ["Work"],
            "internetMessageId": "<a@x>",
            "from": { "emailAddress": { "name": "Bob", "address": "bob@x" } },
            "toRecipients": [{ "emailAddress": { "name": "Al" } }],
            "sentDateTime": "bad",
            "receivedDateTime": "2026-11-24T10:00:00Z",
            "hasAttachments": false,
        });
        let envelope = msgraph_pim_envelope(serde_json::from_value(message).unwrap());
        assert_eq!(
            ("m1", Some("a@x")),
            (envelope.id.as_str(), envelope.message_id.as_deref())
        );
        let flags = Vec::from_iter(envelope.flags.iter().map(|flag| flag.raw.as_str()));
        assert_eq!(vec!["\\Seen", "\\Draft", "$Important", "Work"], flags);
        assert_eq!("bob@x", envelope.from[0].email);
        assert_eq!(
            ("", Some("Al")),
            (
                envelope.to[0].email.as_str(),
                envelope.to[0].name.as_deref()
            )
        );
        let date = envelope.date.unwrap().to_rfc3339();
        assert_eq!("2026-11-24T10:00:00+00:00", date);
        assert_eq!(Some(false), envelope.has_attachment);
    }

    /// A date is read trimmed, a blank one falls back to the received
    /// date, and a message without states carries no flag.
    #[test]
    fn an_envelope_date_is_trimmed_a_blank_one_falling_back() {
        let date = |sent: &str, received: &str| {
            let message = json!({
                "id": "m1",
                "sentDateTime": sent,
                "receivedDateTime": received,
            });
            let envelope = msgraph_pim_envelope(serde_json::from_value(message).unwrap());
            assert!(envelope.flags.is_empty());
            envelope.date.map(|date| date.to_rfc3339())
        };

        let at = "2026-11-24T10:00:00+05:30";
        assert_eq!(Some(at), date(" 2026-11-24T10:00:00+05:30 ", "").as_deref());
        assert_eq!(Some(at), date("  ", at).as_deref());
        assert_eq!(None, date("", " "));
    }

    fn api(status: u16, code: &str) -> MsgraphApiError {
        MsgraphApiError {
            status,
            code: String::from(code),
            ..Default::default()
        }
    }

    #[test]
    fn a_refusal_codes_quota_before_throttling_before_403() {
        let code = |err: MsgraphApiError| refusal(&err).map(PimErrorCode::name);
        assert_eq!(Some("quota-exceeded"), code(api(429, "ErrorQuotaExceeded")));
        assert_eq!(Some("quota-exceeded"), code(api(507, "")));
        assert_eq!(Some("rate-limited"), code(api(429, "")));
        assert_eq!(
            Some("permission-denied"),
            code(api(403, "ErrorAccessDenied"))
        );
        assert_eq!(None, code(api(500, "")));
    }

    #[test]
    fn a_code_is_read_without_taking_the_error() {
        let code = |status, code| {
            let err = MsgraphSendError::Api(Box::new(api(status, code)));
            let read = MsgraphPimConfig::error_code(&err);
            assert_eq!(read.name(), failed(err).code.name());
            read.name()
        };

        assert_eq!(code(401, "InvalidToken"), "secret");
        assert_eq!(code(400, "ErrorQuotaExceeded"), "quota-exceeded");
        assert_eq!(code(429, ""), "rate-limited");
        assert_eq!(code(403, "ErrorAccessDenied"), "permission-denied");
        assert_eq!(code(404, "ErrorItemNotFound"), "backend");
        assert_eq!(code(409, "ErrorFolderExists"), "backend");
        assert_eq!(code(412, ""), "backend");

        let err = MsgraphSendError::InvalidRequest(String::from("No"));
        assert_eq!(MsgraphPimConfig::error_code(&err).name(), "backend");
    }

    fn answer(id: &str, status: u16, body: Option<Value>) -> MsgraphBatchResponse {
        MsgraphBatchResponse {
            id: String::from(id),
            status,
            headers: Default::default(),
            body,
        }
    }

    #[test]
    fn batch_answers_take_the_slot_of_their_index() {
        let answers = vec![
            answer("2", 204, None),
            answer("0", 200, None),
            answer("9", 200, None),
        ];
        let slots = Vec::from_iter(
            answered(answers, 3)
                .into_iter()
                .map(|a| a.map(|a| a.status)),
        );
        assert_eq!(vec![Some(200), None, Some(204)], slots);
    }

    #[test]
    fn a_batched_call_failed_is_an_item_error() {
        let failure = |answer| match part("m1", answer) {
            Ok(_) => panic!("expected an item error"),
            Err((id, err)) => (id, err.code.name(), err.text, err.sources),
        };
        let strings = |items: &[&str]| Vec::from_iter(items.iter().map(|item| String::from(*item)));
        let error = |code: &str, message: &str| {
            Some(json!({ "error": { "code": code, "message": message } }))
        };

        let missing = failure(None);
        let text = "Graph batch answer holds no response for this message";
        assert_eq!(
            (Some(String::from("m1")), "backend", String::from(text)),
            (missing.0, missing.1, missing.2)
        );
        let gone = failure(Some(answer("0", 404, error("ErrorItemNotFound", ""))));
        let text = String::from("Graph refused the message: unknown Microsoft Graph API error");
        let sources = strings(&["HTTP 404", "ErrorItemNotFound"]);
        assert_eq!(
            ("message-not-found", text, sources),
            (gone.1, gone.2, gone.3)
        );
        let malformed = failure(Some(answer(
            "0",
            400,
            error("ErrorInvalidIdMalformed", "Bad"),
        )));
        assert_eq!("message-not-found", malformed.1);
        let denied = failure(Some(answer("0", 403, error("Denied\u{7}", "No \u{1b}way"))));
        let text = String::from("Graph refused the message: No \u{fffd}way");
        let sources = strings(&["HTTP 403", "Denied\u{fffd}"]);
        assert_eq!(
            ("permission-denied", text, sources),
            (denied.1, denied.2, denied.3)
        );
    }

    #[test]
    fn a_message_graph_does_not_know_is_not_found_with_its_answer() {
        let unread = |api| {
            let err = unread("m1", MsgraphSendError::Api(Box::new(api)));
            (err.code.name(), err.text)
        };
        let missing = ("message-not-found", String::from("Message `m1` not found"));
        assert_eq!(missing, unread(api(404, "ErrorItemNotFound")));
        assert_eq!(missing, unread(api(400, "ErrorInvalidIdMalformed")));
        assert_eq!("backend", unread(api(400, "ErrorInvalidRequest")).0);
        assert_eq!("permission-denied", unread(api(403, "")).0);
    }
}
