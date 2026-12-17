//! # PIM
//!
//! Microsoft Graph as a backend of io-pim's contract:
//! [`MsgraphPimBackend`] lists the mail folders as mailboxes and the
//! envelopes of one, searches them, reads a message, sends one and files
//! its copy, writes
//! the flags of messages, copies, moves and deletes them, over the
//! session it keeps between calls, its token asked of the host when the
//! session opens.
//!
//! It declares what it serves, each capability with its level and its
//! note (io-pim's `PimCapabilities`), the others answered `Unsupported`,
//! and its session is built before a command, no request sent
//! (`PimSession`).

use core::{error::Error, time::Duration};

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};

use chrono::DateTime;
use io_free::{io::Io, vocab::Yields};
use io_net::NetIo;
use io_pim::{
    capability::{
        PimCapabilities, PimCapability as C, PimSearchOption as O,
        PimSupport::{self, Full, None as Not, Partial},
    },
    error::{PimError, PimErrorCode, Result, pim_text_sanitize},
    mail::{
        envelope::{PimAddress, PimEnvelope, PimEnvelopeList, PimEnvelopes},
        flag::{PimFlag, PimFlagIana, PimFlagOp, PimFlagWrite, PimFlagged, pim_flags},
        header::pim_message_id,
        mailbox::{
            PimMailbox, PimMailboxCreate, PimMailboxDelete, PimMailboxList, PimMailboxRename,
            PimMailboxRole, PimMailboxes, pim_mailbox_duplicate,
        },
        message::{
            PimDeletion, PimMessage, PimMessageAdd, PimMessageCopy, PimMessageGet, PimMessageMove,
            PimMessageTrash, PimMessagesDeleted, PimMessagesDone, PimSubmit, pim_message_missing,
        },
        search::{
            PimEnvelopeSearch, PimSearch, PimSearchFilter, PimSearchText, pim_envelopes_sort,
            pim_search_unsupported,
        },
        vacation::{PimVacationGet, PimVacationSet},
    },
    secret::{PimSecretGet, PimSecretKey},
    session::PimSession,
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
const GRAPH_DAYS: &str =
    "Microsoft Graph search compares days alone; give a day (`date:2026-11-24..`) or `today`";

/// Why no flag is searched.
const GRAPH_FLAG: &str = "KQL has no flag property, and Graph takes no `$filter` beside `$search`";

/// What a page-local sort leaves out.
const PAGE_SORT: &str = "orders the fetched page only, the server answering in its own order";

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

/// The Graph account: the OAuth 2.0 token, the owner of the mailbox and
/// the protocols an `https` connection offers through ALPN.
pub struct MsgraphPimConfig {
    /// The key of the bearer token.
    pub token: PimSecretKey,
    /// The owner of the mailbox, `me`, a user id or a principal name.
    pub user_id: String,
    /// The protocols an `https` connection offers through ALPN.
    pub alpn: Vec<String>,
}

/// The Graph backend: its configuration, the session it keeps between
/// calls, and the bytes of the message it sent last, whose copy Graph
/// filed itself.
pub struct MsgraphPimBackend {
    /// The account.
    pub config: MsgraphPimConfig,
    /// The session kept between calls.
    pub session: Option<MsgraphSession>,
    /// The message sent last, until a copy of it is added.
    pub sent: Option<Vec<u8>>,
}

impl MsgraphPimBackend {
    /// The kept session, else one built on the token asked of the host, no
    /// request sent. A refused token stays with the host.
    pub async fn session<V: Yields<PimSecretGet>>(
        &mut self,
        io: Io<V>,
    ) -> Result<&mut MsgraphSession> {
        if let Some(kept) = self.session.take() {
            return Ok(self.session.insert(kept));
        }

        let token = io.r#yield::<PimSecretGet, _, _>(self.config.token, |token| token);
        let token = token.await?;
        let auth = format!("Bearer {}", token.expose_secret());
        let mut session = MsgraphSession::new(SecretString::from(auth));
        session.user_id = self.config.user_id.clone();
        session.layer.alpn = self.config.alpn.clone();
        Ok(self.session.insert(session))
    }

    /// The folders under `parent`, the top when `None`, every page read;
    /// with `namesake`, the hidden ones too, and the pages only up to the
    /// first holding a folder of that name.
    async fn children<V: NetIo + Yields<PimSecretGet>>(
        &mut self,
        io: Io<V>,
        parent: Option<&str>,
        namesake: Option<&str>,
    ) -> Result<Vec<MsgraphMailFolder>> {
        let params = MsgraphMailFolderListParams {
            top: Some(FOLDERS_TOP),
            include_hidden_folders: namesake.map(|_| true),
            ..Default::default()
        };
        let session = self.session(io).await?;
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
    async fn folders<V: NetIo + Yields<PimSecretGet>>(
        &mut self,
        io: Io<V>,
        path: Option<&str>,
    ) -> Result<Vec<(String, MsgraphMailFolder)>> {
        let top = self.children(io, None, None).await?.into_iter().rev();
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
                let children = self.children(io, Some(&id), None).await?.into_iter().rev();
                stack.extend(children.map(|child| (prefix.clone(), child)));
            }
        }

        Ok(folders)
    }

    /// The id of the folder Graph knows by `value`, else its answer when
    /// it knows none: 404, 400 `ErrorInvalidIdMalformed`, or a value no
    /// path segment carries.
    async fn folder_id<V: NetIo + Yields<PimSecretGet>>(
        &mut self,
        io: Io<V>,
        value: &str,
    ) -> Result<core::result::Result<String, MsgraphSendError>> {
        let session = self.session(io).await?;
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

    /// The id of the folder `mailbox` names: as an id first when shaped
    /// like one (a hidden folder), then as a path, then by the well-known
    /// name of its role or spelling. Several at one path are refused, none
    /// is `mailbox-not-found` with Graph's last answer.
    async fn resolve<V: NetIo + Yields<PimSecretGet>>(
        &mut self,
        io: Io<V>,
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
            match self.folder_id(io, mailbox).await? {
                Ok(id) => return Ok(id),
                Err(err) => unknown = Some(err),
            }
        }

        let named = self.folders(io, Some(mailbox)).await?;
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
            match self.folder_id(io, name).await? {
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
    async fn batch<V: NetIo + Yields<PimSecretGet> + TimeIo>(
        &mut self,
        io: Io<V>,
        mut requests: Vec<MsgraphBatchRequest>,
    ) -> Result<Vec<MsgraphBatchResponse>> {
        let session = self.session(io).await?;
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
    async fn roles<V: NetIo + Yields<PimSecretGet> + TimeIo>(
        &mut self,
        io: Io<V>,
    ) -> Result<Vec<(String, PimMailboxRole)>> {
        let user = user_path(&self.config.user_id).map_err(failed)?;
        let requests = ROLES.iter().map(|(name, _)| MsgraphBatchRequest {
            id: name.to_string(),
            method: String::from("GET"),
            url: format!("/{user}/mailFolders/{name}?$select=id"),
            ..Default::default()
        });
        let mut roles = Vec::new();

        for response in self.batch(io, requests.collect()).await? {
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
    async fn found<'a, V: NetIo + Yields<PimSecretGet> + TimeIo>(
        &mut self,
        io: Io<V>,
        folder: &str,
        ids: &[&'a str],
    ) -> Result<(Vec<(&'a str, String)>, Vec<(Option<String>, PimError)>)> {
        let user = user_path(&self.config.user_id).map_err(failed)?;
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
        let answers = self.batch(io, gets.collect()).await?;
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
    async fn write<V: NetIo + Yields<PimSecretGet> + TimeIo>(
        &mut self,
        io: Io<V>,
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
        let answers = self.batch(io, calls.collect()).await?;
        let mut count = 0;

        for ((id, _), answer) in found.iter().zip(answered(answers, found.len())) {
            match part(id, answer) {
                Ok(_) => count += 1,
                Err(err) => errors.push(err),
            }
        }

        Ok(PimMessagesDone { count, errors })
    }
}

/// Microsoft Graph.
impl PimCapabilities for MsgraphPimBackend {
    const CAPABILITIES: &'static [(C, PimSupport)] = &[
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
            Not("no ranking without an index; a pimdir store's index ranks"),
        ),
        (
            C::MailboxCreate,
            Partial("under `--parent`, created at the top then moved under it, two requests"),
        ),
        (C::MailboxRename, Full),
        (
            C::MailboxDelete,
            Partial("the folders it holds are deleted with it"),
        ),
        (
            C::FlagsImportant,
            Partial("`importance: high`, the sender's priority rather than the reader's mark"),
        ),
        (
            C::FlagsJunk,
            Not("Graph has no junk mark; `message move` to the Junk Email folder"),
        ),
        (
            C::Vacation,
            Not("Graph keeps it in `mailboxSettings`, which io-msgraph does not cover yet"),
        ),
        (
            C::EnvelopeSearch,
            Partial("text matches by KQL words, and results come in relevance order"),
        ),
        (
            C::MessageAdd,
            Not("Graph creates drafts only; `msgraph messages create` makes one"),
        ),
        (C::MessageCopy, Full),
        (C::MessageRemove, Full),
        (C::MessageTrash, Full),
        (C::FlagsAnswered, Not("Graph has no field for it")),
        (C::FlagsDraft, Not("Graph's `isDraft` is read-only")),
        (C::Submit, Full),
        (
            C::SubmitCopy,
            Partial(
                "Graph files every message it sends in Sent Items itself: `--save` and `message.send.save-copy` are ignored on a send, `--no-save` refused",
            ),
        ),
    ];
}

impl<V: Yields<PimSecretGet>> PimSession<V> for MsgraphPimBackend {
    /// The kept session, else one built on the token ([`Self::session`]),
    /// no request sent.
    async fn session_open(&mut self, io: Io<V>) -> Result<()> {
        self.session(io).await.map(drop)
    }
}

impl<V> PimVacationGet<V> for MsgraphPimBackend {}

impl<V> PimVacationSet<V> for MsgraphPimBackend {}

impl<V: NetIo + Yields<PimSecretGet> + TimeIo> PimMailboxList<V> for MsgraphPimBackend {
    /// Every folder named by its path, each followed by its children, a
    /// well-known one carrying its role. With `counts`, the unread count
    /// as Graph gives it and the messages counted by a batched `$count`
    /// (`totalItemCount` counts other items too, only its 0 is trusted);
    /// a refused count is an item error, the folder listed uncounted.
    async fn mailbox_list(&mut self, io: Io<V>, counts: bool) -> Result<PimMailboxes> {
        let roles = self.roles(io).await?;
        let folders = self.folders(io, None).await?;
        let user = user_path(&self.config.user_id).map_err(failed)?;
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
            false => self.batch(io, requests).await?,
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

        Ok(PimMailboxes { mailboxes, errors })
    }
}

impl<V: NetIo + Yields<PimSecretGet>> PimEnvelopeList<V> for MsgraphPimBackend {
    /// The page of the folder `mailbox` names, resolved as `resolve` does,
    /// by `$skip`, read one past it (Graph gives a next link after an
    /// exactly full last page too); without a size, every page. No total,
    /// no size, no `In-Reply-To:`; the attachment mark always given.
    async fn envelope_list(
        &mut self,
        io: Io<V>,
        mailbox: &str,
        page: u32,
        size: Option<u32>,
        _attachment: bool,
    ) -> Result<PimEnvelopes> {
        let folder = self.resolve(io, mailbox).await?;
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
        let session = self.session(io).await?;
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

impl<V: NetIo + Yields<PimSecretGet>> PimEnvelopeSearch<V> for MsgraphPimBackend {
    /// The envelopes [`PimEnvelopeList`] reads, those of the messages the
    /// search's filter matches as a KQL `$search`, a lone message id as a
    /// `$filter` on `internetMessageId`, matched as KQL does, not by
    /// substring; without a filter, the listing. Graph refusing `$skip`
    /// and `$orderby` beside `$search`, the links reach one message past
    /// the page, every page without a size, then sorted in the search's
    /// order, the newest first without one, Graph answering by relevance.
    async fn envelope_search(
        &mut self,
        io: Io<V>,
        mailbox: &str,
        search: &PimSearch<'_>,
        page: u32,
        size: Option<u32>,
        attachment: bool,
    ) -> Result<PimEnvelopes> {
        let Some(filter) = search.filter else {
            let listed = self.envelope_list(io, mailbox, page, size, attachment);
            let mut listed = listed.await?;
            pim_envelopes_sort(&mut listed.envelopes, search.sort);
            return Ok(listed);
        };

        let folder = self.resolve(io, mailbox).await?;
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
        let session = self.session(io).await?;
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

impl<V: NetIo + Yields<PimSecretGet>> PimMailboxCreate<V> for MsgraphPimBackend {
    /// Creates the folder `name` at the top, then moves it under `parent`,
    /// resolved as listed, when given, io-msgraph creating only top-level
    /// folders; a failed move leaves it at the top, the error says so. A
    /// namesake, even hidden, is `mailbox-duplicate`.
    async fn mailbox_create(
        &mut self,
        io: Io<V>,
        name: &str,
        parent: Option<&str>,
    ) -> Result<(Option<String>, String)> {
        let parent = match parent {
            Some(parent) => Some(self.resolve(io, parent).await?),
            None => None,
        };
        if let Some(parent) = parent.as_deref() {
            let children = self.children(io, Some(parent), Some(name)).await?;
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
        let session = self.session(io).await?;
        let create = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_create(http, auth, user, &folder).await
        };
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
            return Ok((Some(created.id), name.to_string()));
        };

        let id = created.id.as_str();
        let moved = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_move(http, auth, user, id, &parent).await
        };
        match session.run(io, moved).await {
            Ok(moved) => Ok((Some(moved.response.id), name.to_string())),
            Err(err) => Err(context(
                format!("Folder `{name}` created at the top, not moved under `{parent}`"),
                err,
            )),
        }
    }
}

impl<V: NetIo + Yields<PimSecretGet>> PimMailboxRename<V> for MsgraphPimBackend {
    /// Renames the folder, resolved as listed, its parent and id kept.
    async fn mailbox_rename(
        &mut self,
        io: Io<V>,
        mailbox: &str,
        name: &str,
    ) -> Result<(Option<String>, String)> {
        let id = self.resolve(io, mailbox).await?;
        let folder = MsgraphMailFolder {
            display_name: name.to_string(),
            ..Default::default()
        };
        let session = self.session(io).await?;
        let update = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_update(http, auth, user, &id, &folder).await
        };
        session.run(io, update).await.map_err(failed)?;
        Ok((Some(id), name.to_string()))
    }
}

impl<V: NetIo + Yields<PimSecretGet>> PimMailboxDelete<V> for MsgraphPimBackend {
    /// Deletes the folder, resolved as listed, with the messages and the
    /// folders it holds.
    async fn mailbox_delete(&mut self, io: Io<V>, mailbox: &str) -> Result<String> {
        let id = self.resolve(io, mailbox).await?;
        let session = self.session(io).await?;
        let delete = async |http, auth: &_, user: &_| {
            msgraph_mail_folder_delete(http, auth, user, &id).await
        };
        session.run(io, delete).await.map_err(failed)?;
        Ok(id)
    }
}

impl<V: NetIo + Yields<PimSecretGet>> PimMessageGet<V> for MsgraphPimBackend {
    /// A plain get of the message's folder and flags, which must be the
    /// folder, by id else resolved as listed, Graph ids naming messages
    /// account-wide; then its MIME form (`$value`). With `seen`, `isRead`
    /// patched on.
    async fn message_get(
        &mut self,
        io: Io<V>,
        mailbox: &str,
        id: &str,
        seen: bool,
    ) -> Result<PimMessage> {
        let select = Some("id,parentFolderId,isRead,isDraft,importance,flag,categories");
        let session = self.session(io).await?;
        let get = async |http, auth: &_, user: &_| {
            msgraph_message_get(http, auth, user, id, select, None).await
        };
        let message = session.run(io, get).await;
        let message = message.map_err(|err| unread(id, err))?.response;
        let folder = message.parent_folder_id.as_deref();
        if folder != Some(mailbox) && folder != Some(&*self.resolve(io, mailbox).await?) {
            let text = format!("Message `{id}` not found in `{mailbox}`");
            return Err(PimError::new(PimErrorCode::MessageNotFound, text));
        }

        let session = self.session(io).await?;
        let get =
            async |http, auth: &_, user: &_| msgraph_message_get_raw(http, auth, user, id).await;
        let raw = session.run(io, get).await;
        let raw = raw.map_err(|err| unread(id, err))?.response;
        let mut flags = flags(&message);

        if seen {
            let seen = [PimFlag::from_iana(PimFlagIana::Seen)];
            let patch = patch(&seen, PimFlagOp::Add);
            let session = self.session(io).await?;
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

impl<V: NetIo + Yields<PimSecretGet>> PimSubmit<V> for MsgraphPimBackend {
    /// Sends the message (`sendMail`, MIME form), Graph filing it in Sent
    /// Items itself; its bytes kept for the copy.
    async fn submit(&mut self, io: Io<V>, message: &[u8]) -> Result<()> {
        let session = self.session(io).await?;
        let send = async |http, auth: &_, user: &_| {
            msgraph_mail_send_mime(http, auth, user, message).await
        };
        session.run(io, send).await.map_err(failed)?;
        self.sent = Some(message.to_vec());
        Ok(())
    }
}

impl<V> PimMessageAdd<V> for MsgraphPimBackend {
    /// The message sent last is the copy Graph filed in Sent Items, any
    /// mailbox asked: nothing is sent, no id given. Graph adds no other,
    /// a message it creates staying a draft.
    async fn message_add(
        &mut self,
        _io: Io<V>,
        _mailbox: &str,
        message: &[u8],
        _flags: &[PimFlag],
    ) -> Result<Option<String>> {
        match self.sent.take().is_some_and(|sent| sent == message) {
            true => Ok(None),
            false => Err(PimError::new(
                PimErrorCode::Backend,
                "Microsoft Graph does not support adding messages",
            )),
        }
    }
}

impl<V: NetIo + Yields<PimSecretGet> + TimeIo> PimFlagWrite<V> for MsgraphPimBackend {
    /// Patches the [`patch`] of `flags` on the messages of `ids` the folder,
    /// resolved as listed, holds, as [`MsgraphPimBackend::found`] finds
    /// them; one batched `PATCH` each, none for an empty patch. A message
    /// Graph could not answer is an item error.
    async fn flag_write(
        &mut self,
        io: Io<V>,
        mailbox: &str,
        ids: &[&str],
        flags: &[PimFlag],
        op: PimFlagOp,
    ) -> Result<PimFlagged> {
        let folder = self.resolve(io, mailbox).await?;
        let (found, errors) = self.found(io, &folder, ids).await?;
        let patch = patch(flags, op);
        if patch == MsgraphMessage::default() {
            let count = found.len();
            return Ok(PimFlagged { count, errors });
        }

        let text = "Cannot serialize the message patch";
        let body = serde_json::to_value(&patch);
        let body = body.map_err(|err| backend(err).wrap(PimErrorCode::Backend, text))?;
        let done = self
            .write(io, found, errors, "PATCH", "", Some(body))
            .await?;
        let (count, errors) = (done.count, done.errors);
        Ok(PimFlagged { count, errors })
    }
}

impl<V: NetIo + Yields<PimSecretGet> + TimeIo> PimMessageCopy<V> for MsgraphPimBackend {
    /// Copies the messages of `ids` the folder `from` holds, as
    /// [`MsgraphPimBackend::found`] finds them, into the folder `to`, both
    /// resolved as listed, one batched `copy` each.
    async fn message_copy(
        &mut self,
        io: Io<V>,
        from: &str,
        to: &str,
        ids: &[&str],
    ) -> Result<PimMessagesDone> {
        let from = self.resolve(io, from).await?;
        let to = self.resolve(io, to).await?;
        let (found, errors) = self.found(io, &from, ids).await?;
        let body = json!({ "destinationId": to });
        self.write(io, found, errors, "POST", "/copy", Some(body))
            .await
    }
}

impl<V: NetIo + Yields<PimSecretGet> + TimeIo> PimMessageMove<V> for MsgraphPimBackend {
    /// Moves the messages of `ids` the folder `from` holds, as
    /// [`MsgraphPimBackend::found`] finds them, into the folder `to`, both
    /// resolved as listed, one batched `move` each; into `from` itself,
    /// they stay.
    async fn message_move(
        &mut self,
        io: Io<V>,
        from: &str,
        to: &str,
        ids: &[&str],
    ) -> Result<PimMessagesDone> {
        let from = self.resolve(io, from).await?;
        let to = self.resolve(io, to).await?;
        let (found, errors) = self.found(io, &from, ids).await?;
        if from == to {
            let count = found.len();
            return Ok(PimMessagesDone { count, errors });
        }

        let body = json!({ "destinationId": to });
        self.write(io, found, errors, "POST", "/move", Some(body))
            .await
    }
}

impl<V: NetIo + Yields<PimSecretGet> + TimeIo> PimMessageTrash<V> for MsgraphPimBackend {
    /// The well-known Deleted Items folder, `None` when Graph knows none.
    async fn mailbox_trash(&mut self, io: Io<V>) -> Result<Option<String>> {
        Ok(self.folder_id(io, "deleteditems").await?.ok())
    }

    /// The folder `mailbox` names, as listed.
    async fn mailbox_resolve(&mut self, io: Io<V>, mailbox: &str) -> Result<String> {
        self.resolve(io, mailbox).await
    }

    /// Deletes for good the messages of `ids` the folder holds, as
    /// [`MsgraphPimBackend::found`] finds them, one batched `DELETE` each.
    async fn message_expunge(
        &mut self,
        io: Io<V>,
        mailbox: &str,
        ids: &[&str],
    ) -> Result<PimMessagesDeleted> {
        let (found, errors) = self.found(io, mailbox, ids).await?;
        let done = self.write(io, found, errors, "DELETE", "", None).await?;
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
        Q::Date(date) => format!("sent:{}", date.format("%Y-%m-%d")),
        Q::AfterDate(date) => format!("sent>{}", date.format("%Y-%m-%d")),
        Q::BeforeDate(date) => format!("sent<{}", date.format("%Y-%m-%d")),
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

/// The envelope of a listed message, its flags as [`flags`] reads them,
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

/// The code of what Graph refused: a quota (`ErrorQuotaExceeded`, or a
/// 507) whatever the status, then a throttling 429, then a 403.
fn refusal(err: &MsgraphApiError) -> Option<PimErrorCode> {
    match (err.status, err.code.as_str()) {
        (_, "ErrorQuotaExceeded") | (507, _) => Some(PimErrorCode::QuotaExceeded),
        (429, _) => Some(PimErrorCode::RateLimited),
        (403, _) => Some(PimErrorCode::PermissionDenied),
        _ => None,
    }
}

/// A request that failed, coded by Graph's refusal, else `backend`, its
/// causes kept.
fn failed(err: MsgraphSendError) -> PimError {
    let code = err.api().and_then(refusal);
    PimError::caused(code.unwrap_or(PimErrorCode::Backend), &err as &dyn Error)
}

/// The failure of a request reading the message `id`: not found, Graph's
/// answer kept as sources, when Graph knows no such message (404, or 400
/// `ErrorInvalidIdMalformed`), else as [`failed`] codes it.
fn unread(id: &str, err: MsgraphSendError) -> PimError {
    let unknown = |api: &MsgraphApiError| match api.status {
        404 => true,
        400 => api.code == "ErrorInvalidIdMalformed",
        _ => false,
    };
    if !err.api().is_some_and(unknown) {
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

#[cfg(test)]
mod tests {
    use core::{future::Future, pin::pin};

    use alloc::{boxed::Box, collections::VecDeque, string::String, vec, vec::Vec};

    use chrono::{DateTime, NaiveDate};
    use io_free::{
        buffer::{Handle, ReadBuffer},
        io::Io,
        pump::{Pump, PumpState},
        vocab,
    };
    use io_net::{NetAnswer, NetOutput, NetYield};
    use io_pim::{
        mail::{
            envelope::PimEnvelopeList,
            flag::{PimFlag, PimFlagOp},
            search::{PimSearchFilter, PimSearchText},
        },
        secret::{PimSecretGet, PimSecretKey},
    };
    use secrecy::SecretString;
    use serde_json::{Value, json};

    use crate::{
        pim::*,
        v1::{client::MsgraphSession, rest::batch::MsgraphBatchResponse, send::MsgraphApiError},
    };

    vocab! {
        Hand, HandYield, HandOutput {
            Net(group io_net::net_group),
            SecretGet(PimSecretGet),
        }
    }

    const IO: Io<Hand> = Io::new();

    /// Runs `coroutine` over [`Hand`], each connect answered `Handle(0)`,
    /// each read the next of `reads`, each token asked `t`: its output and
    /// what it wrote, with a line in angle brackets for each token asked.
    fn hand<F: Future>(reads: &[Vec<u8>], coroutine: F) -> (F::Output, String) {
        let coroutine = pin!(coroutine);
        let mut buffer = ReadBuffer::new(1024, 64 * 1024);
        let mut pump = Pump::<Hand, _, _>::new(coroutine, &mut buffer);
        let mut reads = VecDeque::from_iter(reads.iter());
        let mut written = Vec::new();

        let output = loop {
            let (request, mut answer) = match pump.resume() {
                PumpState::Yielded { request, answer } => (request, answer),
                PumpState::Complete(output) => break output,
            };

            match request {
                HandYield::Net(NetYield::Connect(_)) => {
                    answer.reply(HandOutput::Net(NetOutput::Connect(Ok(Handle(0)))));
                }
                HandYield::Net(NetYield::Write(params)) => {
                    written.extend_from_slice(&params.bytes);
                    answer.reply(HandOutput::Net(NetOutput::Write(Ok(()))));
                }
                HandYield::Net(NetYield::Read(params)) => {
                    let chunk = reads.pop_front().map(Vec::as_slice).unwrap_or_default();
                    let spare = answer.spare(params.handle).expect("read buffer full");
                    spare[..chunk.len()].copy_from_slice(chunk);
                    answer.filled(params.handle, chunk.len());
                }
                HandYield::Net(NetYield::Close(_)) => {
                    answer.reply(HandOutput::Net(NetOutput::Close(Ok(()))));
                }
                HandYield::SecretGet(PimSecretKey(key)) => {
                    written.extend_from_slice(format!("<get {key}>\r\n").as_bytes());
                    answer.reply(HandOutput::SecretGet(Ok(SecretString::from("t"))));
                }
                _ => panic!("a binding asks no other request"),
            }
        };

        assert!(reads.is_empty(), "{} reads never asked", reads.len());
        (output, String::from_utf8(written).unwrap())
    }

    /// A 200 carrying `body`.
    fn ok(body: Value) -> Vec<u8> {
        let body = body.to_string();
        let len = body.len();
        format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n{body}").into_bytes()
    }

    /// A backend over a kept session.
    fn backend() -> MsgraphPimBackend {
        let mut session = MsgraphSession::new(SecretString::from("Bearer t"));
        session.layer.probe = false;
        let config = MsgraphPimConfig {
            token: PimSecretKey(0),
            user_id: String::from("me"),
            alpn: Vec::new(),
        };
        MsgraphPimBackend {
            config,
            session: Some(session),
            sent: None,
        }
    }

    /// A session opens on the token as a bearer credential, the owner and
    /// the ALPN of the account, the token asked of the host, no request
    /// sent, and is kept after.
    #[test]
    fn a_session_opens_on_the_bearer_token_and_is_kept() {
        use secrecy::ExposeSecret;

        let mut msgraph = backend();
        msgraph.session = None;
        msgraph.config.user_id = String::from("a@x.org");
        msgraph.config.alpn = vec![String::from("http/1.1")];

        let (session, written) = hand(&[], msgraph.session(IO));
        let session = session.unwrap();
        assert_eq!("Bearer t", session.http_auth.expose_secret());
        assert_eq!("a@x.org", session.user_id);
        assert_eq!(vec![String::from("http/1.1")], session.layer.alpn);
        assert_eq!("<get 0>\r\n", written);

        msgraph.session.as_mut().unwrap().user_id = String::from("kept");
        let (session, written) = hand(&[], msgraph.session(IO));
        assert_eq!("kept", session.unwrap().user_id);
        assert!(written.is_empty());
    }

    /// A folder id, which a mailbox shaped like one resolves to first.
    const FOLDER: &str = "AAMkAGI2THVSAAA0000000000000000000=";

    fn list(page: u32, size: u32, messages: Value) -> (PimEnvelopes, String) {
        let responses = [
            ok(json!({ "id": FOLDER })),
            ok(json!({ "value": messages })),
        ];
        let mut backend = backend();
        let run = backend.envelope_list(IO, FOLDER, page, Some(size), false);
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

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 24).unwrap()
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
