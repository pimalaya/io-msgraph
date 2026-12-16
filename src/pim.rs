//! # PIM
//!
//! Microsoft Graph as a backend of io-pim's contract:
//! [`MsgraphPimBackend`] lists the mail folders as mailboxes and the
//! envelopes of one, sends a message and files its copy, over the session
//! it keeps between calls, its token resolved through io-pim's secret
//! when the session opens.

use core::{error::Error, iter, time::Duration};

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use chrono::DateTime;
use io_free::{io::Io, vocab::Yields};
use io_net::NetIo;
use io_pim::{
    error::{PimError, PimErrorCode, Result},
    mail::{
        envelope::{PimAddress, PimEnvelope, PimEnvelopeList, PimEnvelopes},
        flag::{PimFlag, PimFlagIana, pim_flags},
        header::pim_message_id,
        mailbox::{
            PimMailbox, PimMailboxCreate, PimMailboxDelete, PimMailboxList, PimMailboxRename,
            PimMailboxRole, PimMailboxes,
        },
        message::{PimMessageAdd, PimSubmit},
    },
    secret::PimSecret,
};
use io_process::ProcessExec;
use io_time::{TimeAsk, TimeIo};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;

use crate::v1::{
    client::MsgraphSession,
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
                MsgraphFlagStatus, MsgraphImportance, MsgraphMessage, MsgraphRecipient,
                list::{MsgraphMessageListParams, msgraph_message_list},
            },
            send_mail::msgraph_mail_send_mime,
        },
    },
    send::{MsgraphApiError, MsgraphSendError, path_segment, user_path},
};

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
    /// The bearer token.
    pub token: PimSecret,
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
    /// The kept session, else one built on the token, no request sent.
    pub async fn session<V: Yields<ProcessExec>>(
        &mut self,
        io: Io<V>,
    ) -> Result<&mut MsgraphSession> {
        if let Some(kept) = self.session.take() {
            return Ok(self.session.insert(kept));
        }

        let token = self.config.token.get(io).await?;
        let auth = format!("Bearer {}", token.expose_secret());
        let mut session = MsgraphSession::new(SecretString::from(auth));
        session.user_id = self.config.user_id.clone();
        session.layer.alpn = self.config.alpn.clone();
        Ok(self.session.insert(session))
    }

    /// The folders under `parent`, the top when `None`, the hidden ones
    /// with `hidden`, every page read.
    async fn children<V: NetIo + Yields<ProcessExec>>(
        &mut self,
        io: Io<V>,
        parent: Option<&str>,
        hidden: bool,
    ) -> Result<Vec<MsgraphMailFolder>> {
        let params = MsgraphMailFolderListParams {
            top: Some(FOLDERS_TOP),
            include_hidden_folders: hidden.then_some(true),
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
    async fn folders<V: NetIo + Yields<ProcessExec>>(
        &mut self,
        io: Io<V>,
        path: Option<&str>,
    ) -> Result<Vec<(String, MsgraphMailFolder)>> {
        let top = self.children(io, None, false).await?.into_iter().rev();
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
                let children = self.children(io, Some(&id), false).await?.into_iter().rev();
                stack.extend(children.map(|child| (prefix.clone(), child)));
            }
        }

        Ok(folders)
    }

    /// The id of the folder Graph knows by `value`, else its answer when
    /// it knows none: 404, 400 `ErrorInvalidIdMalformed`, or a value no
    /// path segment carries.
    async fn folder_id<V: NetIo + Yields<ProcessExec>>(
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
    async fn resolve<V: NetIo + Yields<ProcessExec>>(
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

        let sources = match unknown.map(failed) {
            Some(err) => iter::once(err.text).chain(err.sources).collect(),
            None => Vec::new(),
        };
        let code = PimErrorCode::MailboxNotFound;
        let text = format!("Mailbox `{mailbox}` not found");
        Err(PimError {
            code,
            text,
            sources,
        })
    }

    /// Sends `requests` by batches of [`BATCH_SIZE`], a throttled or 5xx
    /// call sent again after the round's longest `Retry-After` (a second
    /// by default), up to [`BATCH_RETRIES`] times; the answers in no order.
    async fn batch<V: NetIo + Yields<ProcessExec> + TimeIo>(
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
                    let transient = matches!(response.status, 429 | 500 | 502 | 503 | 504);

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
    async fn roles<V: NetIo + Yields<ProcessExec> + TimeIo>(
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
                Ok(folder) => roles.push((folder.id, *role)),
                Err(err) => {
                    let text = format!("Cannot resolve the well-known folder `{name}`");
                    return Err(context(text, err));
                }
            }
        }

        Ok(roles)
    }
}

impl<V: NetIo + Yields<ProcessExec> + TimeIo> PimMailboxList<V> for MsgraphPimBackend {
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
            role: roles.iter().find(|r| r.0 == folder.id).map(|r| r.1),
            total: (counts && folder.total_item_count == Some(0)).then_some(0),
            unread: folder.unread_item_count.filter(|_| counts),
            id: folder.id,
            name,
        });
        let mut mailboxes = Vec::from_iter(mailboxes);
        let mut errors = Vec::new();

        for index in asked {
            let id = index.to_string();
            let text = "Cannot count the messages of the folder";
            let response = responses.iter().position(|r| r.id == id);
            let count = match response.map(|position| responses.swap_remove(position)) {
                Some(response) => response
                    .parse::<MsgraphPage<Value>>()
                    .map_err(|err| context(text, err).sources),
                None => Err(vec![String::from(
                    "Graph batch answer holds no response for this count",
                )]),
            };
            let count = count.and_then(|page| {
                let none = || vec![String::from("Graph answered no `@odata.count`")];
                page.count.ok_or_else(none)
            });
            let Some(mailbox) = mailboxes.get_mut(index) else {
                continue;
            };

            match count {
                Ok(count) => mailbox.total = Some(count),
                Err(sources) => {
                    let code = PimErrorCode::MailboxUnreadable;
                    let text = String::from(text);
                    let error = PimError {
                        code,
                        text,
                        sources,
                    };
                    errors.push((Some(mailbox.id.clone()), error));
                    mailbox.total = None;
                    mailbox.unread = None;
                }
            }
        }

        Ok(PimMailboxes { mailboxes, errors })
    }
}

impl<V: NetIo + Yields<ProcessExec>> PimEnvelopeList<V> for MsgraphPimBackend {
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
                let skip = (page.max(1) - 1).saturating_mul(size);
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
            envelopes: messages.into_iter().map(envelope).collect(),
            more,
            total: None,
            errors: Vec::new(),
        })
    }
}

impl<V: NetIo + Yields<ProcessExec>> PimMailboxCreate<V> for MsgraphPimBackend {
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
        let duplicate = format!("Cannot create mailbox `{name}`: it exists already");

        if let Some(parent) = parent.as_deref() {
            let children = self.children(io, Some(parent), true).await?;
            if children.iter().any(|folder| folder.display_name == name) {
                let text = format!("Microsoft Graph folder `{parent}` holds `{name}`");
                let code = PimErrorCode::MailboxDuplicate;
                return Err(PimError {
                    code,
                    text: duplicate,
                    sources: vec![text],
                });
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
                let code = PimErrorCode::MailboxDuplicate;
                return Err(PimError::wrapped(code, duplicate, &err as &dyn Error));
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

impl<V: NetIo + Yields<ProcessExec>> PimMailboxRename<V> for MsgraphPimBackend {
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

impl<V: NetIo + Yields<ProcessExec>> PimMailboxDelete<V> for MsgraphPimBackend {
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

impl<V: NetIo + Yields<ProcessExec>> PimSubmit<V> for MsgraphPimBackend {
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
                PimErrorCode::Unsupported,
                "Microsoft Graph does not support adding messages",
            )),
        }
    }
}

/// The envelope of a listed message, its flags from its read and draft
/// states, its follow-up flag, its importance and its categories.
fn envelope(message: MsgraphMessage) -> PimEnvelope {
    let flagged = message.flag.as_ref().and_then(|flag| flag.flag_status);
    let marks = [
        (message.is_read == Some(true), PimFlagIana::Seen),
        (
            flagged == Some(MsgraphFlagStatus::Flagged),
            PimFlagIana::Flagged,
        ),
        (
            message.importance == Some(MsgraphImportance::High),
            PimFlagIana::Important,
        ),
        (message.is_draft == Some(true), PimFlagIana::Draft),
    ];
    let marks = marks.into_iter().filter(|mark| mark.0);
    let marks = marks.map(|mark| PimFlag::from_iana(mark.1));
    let categories = message.categories.into_option().unwrap_or_default();
    let flags = pim_flags(marks.chain(categories.into_iter().map(PimFlag::from_raw)));

    let address = |recipient: MsgraphRecipient| PimAddress {
        name: recipient.email_address.name,
        email: recipient.email_address.address.unwrap_or_default(),
    };
    let date = |raw: Option<String>| DateTime::parse_from_rfc3339(raw?.trim()).ok();
    let to = message.to_recipients.into_option().unwrap_or_default();

    PimEnvelope {
        message_id: message
            .internet_message_id
            .as_deref()
            .and_then(pim_message_id),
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

/// A failure worded `text`, the request that failed and its causes as
/// sources, coded as [`failed`] codes it.
fn context(text: impl ToString, err: MsgraphSendError) -> PimError {
    let err = failed(err);
    PimError {
        code: err.code,
        text: text.to_string(),
        sources: iter::once(err.text).chain(err.sources).collect(),
    }
}
