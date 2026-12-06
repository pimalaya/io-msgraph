//! # Microsoft Graph client surfaces
//!
//! Two traits and one implementation of them. [`MsgraphClient`] and
//! [`MsgraphClientAsync`] carry the operation surface: implement `run`,
//! which pumps a coroutine over io-http's [`Http`] vocabulary against a
//! transport, and the accessors to the bearer credential and the mailbox
//! owner, and inherit every operation. [`MsgraphClientStd`] is the
//! opinionated blocking implementation: io-http's [`HttpClientStd`], an
//! [`HttpLayer`] keeping one connection per origin over pimalaya-stream's
//! [`NetHost`].
//!
//! The crate picks no TLS provider: the application enables one on
//! pimalaya-stream (`rustls-ring`, `rustls-aws` or `native-tls`), and
//! feature unification hands it to the host. Without one, every request
//! fails at its connection, Graph being served over `https` only.
//!
//! # Example
//!
//! ```rust,no_run
//! use io_msgraph::v1::client::{MsgraphClient, MsgraphClientStd};
//!
//! let mut client = MsgraphClientStd::new("token", Default::default());
//! let me = client.me().unwrap().response;
//!
//! println!("user principal name: {:?}", me.user_principal_name);
//! ```
//!
//! [`HttpLayer`]: io_http::layer::HttpLayer

use core::{fmt, future::Future, time::Duration};

use alloc::{
    boxed::Box,
    string::{String, ToString},
    vec::Vec,
};

use io_free::io::Io;
use io_http::{
    client::{HttpClient, HttpClientError, HttpClientStd},
    coroutine::{Http, HttpSendError},
    rfc6750::bearer::HttpAuthBearer,
};
use pimalaya_stream::{net::NetHost, proxy::Proxy, tls::Tls};
use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::v1::{
    page::{MsgraphPage, msgraph_page_get},
    rest::{
        batch::{MsgraphBatchRequest, MsgraphBatchResponses, msgraph_batch},
        users::{
            MsgraphUser,
            calendars::{
                MsgraphCalendar,
                create::msgraph_calendar_create,
                delete::msgraph_calendar_delete,
                get::msgraph_calendar_get,
                list::{
                    MsgraphCalendarsListParams, MsgraphCalendarsListResponse,
                    msgraph_calendars_list,
                },
                permanent_delete::msgraph_calendar_permanent_delete,
                update::msgraph_calendar_update,
            },
            contact_folders::{
                MsgraphContactFolder,
                child_folders::msgraph_contact_child_folders_list,
                create::msgraph_contact_folder_create,
                delete::msgraph_contact_folder_delete,
                get::msgraph_contact_folder_get,
                list::{
                    MsgraphContactFoldersListParams, MsgraphContactFoldersListResponse,
                    msgraph_contact_folders_list,
                },
                permanent_delete::msgraph_contact_folder_permanent_delete,
                update::msgraph_contact_folder_update,
            },
            contacts::{
                MsgraphContact,
                create::msgraph_contact_create,
                delete::msgraph_contact_delete,
                delta::{
                    MsgraphContactsDeltaResponse, msgraph_contacts_delta,
                    msgraph_contacts_delta_from_link,
                },
                get::msgraph_contact_get,
                list::{
                    MsgraphContactsListParams, MsgraphContactsListResponse, msgraph_contacts_list,
                },
                update::msgraph_contact_update,
            },
            events::{
                MsgraphEvent,
                calendar_view::msgraph_calendar_view,
                create::msgraph_event_create,
                delete::msgraph_event_delete,
                delta::{
                    MsgraphEventsDeltaResponse, msgraph_events_delta,
                    msgraph_events_delta_from_link,
                },
                get::msgraph_event_get,
                instances::msgraph_event_instances,
                list::{
                    MsgraphEventsListParams, MsgraphEventsListResponse, msgraph_events_list,
                    msgraph_events_list_from_link,
                },
                update::msgraph_event_update,
            },
            get::msgraph_user_get,
            mail_folders::{
                MsgraphMailFolder,
                child_folders::msgraph_mail_child_folders_list,
                copy::msgraph_mail_folder_copy,
                create::msgraph_mail_folder_create,
                delete::msgraph_mail_folder_delete,
                get::msgraph_mail_folder_get,
                list::{
                    MsgraphMailFoldersListParams, MsgraphMailFoldersListResponse,
                    msgraph_mail_folders_list,
                },
                r#move::msgraph_mail_folder_move,
                permanent_delete::msgraph_mail_folder_permanent_delete,
                update::msgraph_mail_folder_update,
            },
            messages::{
                MsgraphMessage,
                attachments::{
                    MsgraphAttachment,
                    create::msgraph_attachment_create,
                    delete::msgraph_attachment_delete,
                    get_raw::msgraph_attachment_get_raw,
                    list::{MsgraphAttachmentsListResponse, msgraph_attachments_list},
                },
                copy::msgraph_message_copy,
                create::msgraph_message_create,
                create_mime::msgraph_message_create_mime,
                delete::msgraph_message_delete,
                delta::{
                    MsgraphMessagesDeltaParams, MsgraphMessagesDeltaResponse,
                    msgraph_messages_delta, msgraph_messages_delta_from_link,
                    msgraph_messages_delta_with_params,
                },
                get::msgraph_message_get,
                get_raw::msgraph_message_get_raw,
                list::{
                    MsgraphMessagesListParams, MsgraphMessagesListResponse, msgraph_messages_list,
                },
                r#move::msgraph_message_move,
                permanent_delete::msgraph_message_permanent_delete,
                send::msgraph_message_send,
                update::msgraph_message_update,
            },
            send_mail::{msgraph_mail_send, msgraph_mail_send_mime},
            todo::{
                lists::{
                    MsgraphTodoList,
                    create::msgraph_todo_list_create,
                    delete::msgraph_todo_list_delete,
                    delta::{
                        MsgraphTodoListsDeltaResponse, msgraph_todo_lists_delta,
                        msgraph_todo_lists_delta_from_link,
                    },
                    get::msgraph_todo_list_get,
                    list::{
                        MsgraphTodoListsListParams, MsgraphTodoListsListResponse,
                        msgraph_todo_lists_list, msgraph_todo_lists_list_from_link,
                    },
                    update::msgraph_todo_list_update,
                },
                tasks::{
                    MsgraphTodoTask,
                    checklist_items::list::{
                        MsgraphChecklistItemsListResponse, msgraph_checklist_items_list,
                    },
                    create::msgraph_todo_task_create,
                    delete::msgraph_todo_task_delete,
                    delta::{
                        MsgraphTodoTasksDeltaResponse, msgraph_todo_tasks_delta,
                        msgraph_todo_tasks_delta_from_link,
                    },
                    get::msgraph_todo_task_get,
                    list::{
                        MsgraphTodoTasksListParams, MsgraphTodoTasksListResponse,
                        msgraph_todo_tasks_list, msgraph_todo_tasks_list_from_link,
                    },
                    update::msgraph_todo_task_update,
                },
            },
        },
    },
    send::{MsgraphNoResponse, MsgraphRequest, MsgraphSendError, MsgraphSendOutput, msgraph_send},
};

/// The vocabulary token every client operation runs with.
pub const IO: Io<Http> = Io::new();

/// How long a read of [`MsgraphClientStd`] waits for Graph, by default:
/// 30 s, what the stream of the client waited before.
pub const MSGRAPH_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Errors returned by the client surfaces.
#[derive(Debug, Error)]
pub enum MsgraphClientError {
    /// A coroutine completed with an error: the exchange, Graph's answer
    /// or the request itself.
    #[error(transparent)]
    Send(#[from] MsgraphSendError),
    /// The implementor's own transport failed.
    ///
    /// [`MsgraphClientStd`] answers its network failures to the
    /// coroutine, so they come back in [`Self::Send`]; this variant is for
    /// failures outside any coroutine, such as a JNI upcall or a
    /// runtime-specific socket error.
    #[error(transparent)]
    Transport(Box<dyn core::error::Error + Send + Sync>),
}

impl MsgraphClientError {
    /// The coroutine error, `None` for a transport failure.
    pub fn send_error(&self) -> Option<&MsgraphSendError> {
        match self {
            Self::Send(err) => Some(err),
            Self::Transport(_) => None,
        }
    }

    /// The HTTP exchange failure this error comes from, if any, whatever
    /// the operation: the connection could not be opened
    /// ([`HttpSendError::Connect`], no byte of the request written), was
    /// lost or interrupted once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for a failure of Graph's own: an API error, a redirect, a
    /// response that does not parse, an argument refused; and `None` for a
    /// request refused before any byte of it was sent
    /// ([`HttpSendError::is_refused`]: a URL scheme other than `http` and
    /// `https`, a URL with no host, a head that cannot be serialised),
    /// which fails the same way when sent again.
    ///
    /// It walks the source chain, so that a caller tells a network failure
    /// from a refusal without matching every variant.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        let mut cur: Option<&(dyn core::error::Error + 'static)> = match self {
            Self::Send(err) => return err.http_send_error(),
            Self::Transport(err) => Some(err.as_ref()),
        };

        while let Some(err) = cur {
            if let Some(err) = err.downcast_ref::<HttpSendError>() {
                return (!err.is_refused()).then_some(err);
            }

            if let Some(HttpClientError::Send(err)) = err.downcast_ref::<HttpClientError>() {
                return (!err.is_refused()).then_some(err);
            }

            cur = err.source();
        }

        None
    }
}

/// Emits the [`MsgraphClient`] and [`MsgraphClientAsync`] operation
/// surfaces from a single list of delegations.
///
/// Both traits carry the same one-line bodies, differing only in whether
/// they hand back a value or a future. Writing them twice is how two
/// implementations of one thing drift apart, so the list is written once
/// and expanded twice.
///
/// The invocation opens with `|auth, user|`, the names its coroutine
/// expressions give the bearer credential and the mailbox owner: each
/// generated body clones them out of the client first (see
/// [`MsgraphClient::context`]), so that the coroutine borrows nothing of
/// the client `run` takes mutably.
macro_rules! msgraph_client_methods {
    (
        |$a:ident, $u:ident|
        $(
            $(#[$meta:meta])*
            fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $out:ty {
                $coroutine:expr
            }
        )*
    ) => {
        /// Blocking Microsoft Graph operation surface: implement [`run`],
        /// the credential and mailbox owner accessors, and inherit every
        /// operation.
        ///
        /// [`MsgraphClientStd`] implements it over pimalaya-stream's
        /// `NetHost`; a caller whose transport is its own (an application
        /// host, a platform HTTP stack, an in-memory test double)
        /// implements the same few methods, answering `HttpSend`, and gets
        /// the rest.
        ///
        /// [`run`] takes any future, as io-free pumps them: a coroutine of
        /// another vocabulary, or a future that is no coroutine at all,
        /// compiles and panics at its first resume. The operations below
        /// run over [`Http`].
        ///
        /// The trait is not dyn-compatible, because [`run`] is generic.
        ///
        /// [`run`]: Self::run
        pub trait MsgraphClient {
            /// Runs a coroutine over [`Http`] to completion, answering its
            /// requests against the transport.
            fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
            where
                F: Future<Output = Result<T, E>>,
                MsgraphClientError: From<E>;

            /// The bearer credential every request carries.
            fn http_auth(&self) -> &HttpAuthBearer;

            /// The mailbox owner the operations address: `me`, a user id
            /// or a principal name.
            fn user_id(&self) -> &str;

            /// A copy of the credential and of the mailbox owner, for a
            /// coroutine to borrow while [`Self::run`] borrows the client.
            fn context(&self) -> (HttpAuthBearer, String) {
                (self.http_auth().clone(), self.user_id().to_string())
            }

            /// Sends an arbitrary request built with [`MsgraphRequest`] and
            /// parses its JSON response into `T` ([`msgraph_send`]).
            fn send<T: DeserializeOwned>(
                &mut self,
                request: MsgraphRequest,
            ) -> Result<MsgraphSendOutput<T>, MsgraphClientError> {
                self.run(msgraph_send(IO, request))
            }

            /// Gets the page of `T` an `@odata.nextLink` or an
            /// `@odata.deltaLink` names, asking for at most
            /// `max_page_size` items when given ([`msgraph_page_get`]).
            fn page_get<T: DeserializeOwned>(
                &mut self,
                link: &str,
                max_page_size: Option<u32>,
            ) -> Result<MsgraphSendOutput<MsgraphPage<T>>, MsgraphClientError> {
                let auth = self.http_auth().clone();
                self.run(msgraph_page_get(IO, &auth, link, max_page_size))
            }

            $(
                $(#[$meta])*
                fn $name(
                    &mut self,
                    $($arg: $ty),*
                ) -> Result<MsgraphSendOutput<$out>, MsgraphClientError> {
                    let (auth, user) = self.context();
                    self.run(async move {
                        let $a = &auth;
                        #[allow(unused_variables)]
                        let $u = user.as_str();
                        $coroutine.await
                    })
                }
            )*
        }

        /// Async Microsoft Graph operation surface, the [`MsgraphClient`]
        /// twin for callers whose transport is a future.
        ///
        /// The coroutines know nothing of the runtime: [`run`] answers
        /// their requests with the transport's own futures between two
        /// resumes. The `Send` bounds keep every operation spawnable: a
        /// plain `async fn` in a trait cannot promise that the future it
        /// returns is `Send`, so the return types are spelled out as
        /// `impl Future<..> + Send`, with `Send` as a supertrait so
        /// `&mut Self` carries through, as io-http's `HttpClientAsync`.
        /// [`MsgraphClient`] carries no such bound: a blocking call returns
        /// a value, and requiring `Send` there would exclude a client built
        /// on a thread-affine handle.
        ///
        /// [`run`]: Self::run
        pub trait MsgraphClientAsync: Send {
            /// Runs a coroutine over [`Http`] to completion, answering its
            /// requests against the transport.
            fn run<F, T, E>(
                &mut self,
                coroutine: F,
            ) -> impl Future<Output = Result<T, MsgraphClientError>> + Send
            where
                F: Future<Output = Result<T, E>> + Send,
                T: Send,
                E: Send,
                MsgraphClientError: From<E>;

            /// The bearer credential every request carries.
            fn http_auth(&self) -> &HttpAuthBearer;

            /// The mailbox owner the operations address: `me`, a user id
            /// or a principal name.
            fn user_id(&self) -> &str;

            /// A copy of the credential and of the mailbox owner, for a
            /// coroutine to borrow while [`Self::run`] borrows the client.
            fn context(&self) -> (HttpAuthBearer, String) {
                (self.http_auth().clone(), self.user_id().to_string())
            }

            /// Sends an arbitrary request built with [`MsgraphRequest`] and
            /// parses its JSON response into `T` ([`msgraph_send`]).
            fn send<T: DeserializeOwned + Send>(
                &mut self,
                request: MsgraphRequest,
            ) -> impl Future<Output = Result<MsgraphSendOutput<T>, MsgraphClientError>> + Send
            {
                async move { self.run(msgraph_send(IO, request)).await }
            }

            /// Gets the page of `T` an `@odata.nextLink` or an
            /// `@odata.deltaLink` names, asking for at most
            /// `max_page_size` items when given ([`msgraph_page_get`]).
            fn page_get<T: DeserializeOwned + Send>(
                &mut self,
                link: &str,
                max_page_size: Option<u32>,
            ) -> impl Future<Output = Result<MsgraphSendOutput<MsgraphPage<T>>, MsgraphClientError>>
            + Send {
                let auth = self.http_auth().clone();

                async move {
                    let page = msgraph_page_get(IO, &auth, link, max_page_size);
                    self.run(page).await
                }
            }

            $(
                $(#[$meta])*
                fn $name(
                    &mut self,
                    $($arg: $ty),*
                ) -> impl Future<Output = Result<MsgraphSendOutput<$out>, MsgraphClientError>>
                + Send {
                    let (auth, user) = self.context();

                    async move {
                        let coroutine = async move {
                            let $a = &auth;
                            #[allow(unused_variables)]
                            let $u = user.as_str();
                            $coroutine.await
                        };

                        self.run(coroutine).await
                    }
                }
            )*
        }
    };
}

msgraph_client_methods! {
    |auth, user|

    /// Sends several requests in one HTTP call ([`msgraph_batch`]).
    fn batch(requests: &[MsgraphBatchRequest]) -> MsgraphBatchResponses {
        msgraph_batch(IO, auth, requests)
    }

    /// Gets the profile of the mailbox owner ([`msgraph_user_get`]).
    fn me() -> MsgraphUser {
        msgraph_user_get(IO, auth, user)
    }

    /// Lists the mail folders of the mailbox
    /// ([`msgraph_mail_folders_list`]).
    fn mail_folders_list(
        params: &MsgraphMailFoldersListParams<'_>,
    ) -> MsgraphMailFoldersListResponse {
        msgraph_mail_folders_list(IO, auth, user, params)
    }

    /// Gets a mail folder by id ([`msgraph_mail_folder_get`]).
    fn mail_folder_get(id: &str) -> MsgraphMailFolder {
        msgraph_mail_folder_get(IO, auth, user, id)
    }

    /// Creates a mail folder ([`msgraph_mail_folder_create`]).
    fn mail_folder_create(folder: &MsgraphMailFolder) -> MsgraphMailFolder {
        msgraph_mail_folder_create(IO, auth, user, folder)
    }

    /// Updates a mail folder by id ([`msgraph_mail_folder_update`]).
    fn mail_folder_update(id: &str, folder: &MsgraphMailFolder) -> MsgraphMailFolder {
        msgraph_mail_folder_update(IO, auth, user, id, folder)
    }

    /// Deletes a mail folder by id ([`msgraph_mail_folder_delete`]).
    fn mail_folder_delete(id: &str) -> MsgraphNoResponse {
        msgraph_mail_folder_delete(IO, auth, user, id)
    }

    /// Permanently deletes the mail folder `id`, past Deleted Items
    /// ([`msgraph_mail_folder_permanent_delete`]).
    fn mail_folder_permanent_delete(id: &str) -> MsgraphNoResponse {
        msgraph_mail_folder_permanent_delete(IO, auth, user, id)
    }

    /// Copies a mail folder into a destination folder
    /// ([`msgraph_mail_folder_copy`]).
    fn mail_folder_copy(id: &str, destination: &str) -> MsgraphMailFolder {
        msgraph_mail_folder_copy(IO, auth, user, id, destination)
    }

    /// Moves a mail folder into a destination folder
    /// ([`msgraph_mail_folder_move`]).
    fn mail_folder_move(id: &str, destination: &str) -> MsgraphMailFolder {
        msgraph_mail_folder_move(IO, auth, user, id, destination)
    }

    /// Lists the child folders of a mail folder
    /// ([`msgraph_mail_child_folders_list`]).
    fn mail_child_folders_list(
        id: &str,
        params: &MsgraphMailFoldersListParams<'_>,
    ) -> MsgraphMailFoldersListResponse {
        msgraph_mail_child_folders_list(IO, auth, user, id, params)
    }

    /// Lists the contact folders of the mailbox
    /// ([`msgraph_contact_folders_list`]).
    fn contact_folders_list(
        params: &MsgraphContactFoldersListParams<'_>,
    ) -> MsgraphContactFoldersListResponse {
        msgraph_contact_folders_list(IO, auth, user, params)
    }

    /// Gets a contact folder by id ([`msgraph_contact_folder_get`]).
    fn contact_folder_get(id: &str) -> MsgraphContactFolder {
        msgraph_contact_folder_get(IO, auth, user, id)
    }

    /// Creates a contact folder ([`msgraph_contact_folder_create`]).
    fn contact_folder_create(folder: &MsgraphContactFolder) -> MsgraphContactFolder {
        msgraph_contact_folder_create(IO, auth, user, folder)
    }

    /// Updates a contact folder by id ([`msgraph_contact_folder_update`]).
    fn contact_folder_update(id: &str, folder: &MsgraphContactFolder) -> MsgraphContactFolder {
        msgraph_contact_folder_update(IO, auth, user, id, folder)
    }

    /// Deletes a contact folder by id ([`msgraph_contact_folder_delete`]).
    fn contact_folder_delete(id: &str) -> MsgraphNoResponse {
        msgraph_contact_folder_delete(IO, auth, user, id)
    }

    /// Permanently deletes the contact folder `id`, past Deleted Items
    /// ([`msgraph_contact_folder_permanent_delete`]).
    fn contact_folder_permanent_delete(id: &str) -> MsgraphNoResponse {
        msgraph_contact_folder_permanent_delete(IO, auth, user, id)
    }

    /// Lists the child folders of a contact folder
    /// ([`msgraph_contact_child_folders_list`]).
    fn contact_child_folders_list(
        id: &str,
        params: &MsgraphContactFoldersListParams<'_>,
    ) -> MsgraphContactFoldersListResponse {
        msgraph_contact_child_folders_list(IO, auth, user, id, params)
    }

    /// Lists the contacts of the default Contacts folder, or of the given
    /// contact folder ([`msgraph_contacts_list`]).
    fn contacts_list(
        folder: Option<&str>,
        params: &MsgraphContactsListParams<'_>,
    ) -> MsgraphContactsListResponse {
        msgraph_contacts_list(IO, auth, user, folder, params, None)
    }

    /// Gets a contact by id, optionally expanding the given relations
    /// ([`msgraph_contact_get`]).
    fn contact_get(id: &str, expand: Option<&str>) -> MsgraphContact {
        msgraph_contact_get(IO, auth, user, id, expand)
    }

    /// Creates a contact in the default Contacts folder, or in the given
    /// contact folder ([`msgraph_contact_create`]).
    fn contact_create(folder: Option<&str>, contact: &MsgraphContact) -> MsgraphContact {
        msgraph_contact_create(IO, auth, user, folder, contact)
    }

    /// Updates a contact by id ([`msgraph_contact_update`]).
    fn contact_update(id: &str, contact: &MsgraphContact) -> MsgraphContact {
        msgraph_contact_update(IO, auth, user, id, contact)
    }

    /// Deletes a contact by id ([`msgraph_contact_delete`]).
    fn contact_delete(id: &str) -> MsgraphNoResponse {
        msgraph_contact_delete(IO, auth, user, id)
    }

    /// Starts a contacts delta round over the default Contacts folder, or
    /// over the given contact folder ([`msgraph_contacts_delta`]).
    fn contacts_delta(folder: Option<&str>, select: Option<&str>) -> MsgraphContactsDeltaResponse {
        msgraph_contacts_delta(IO, auth, user, folder, select, None)
    }

    /// Continues a contacts delta round from an `@odata.nextLink`, or
    /// starts the next round from a saved `@odata.deltaLink`
    /// ([`msgraph_contacts_delta_from_link`]).
    fn contacts_delta_from_link(link: &str) -> MsgraphContactsDeltaResponse {
        msgraph_contacts_delta_from_link(IO, auth, link, None)
    }

    /// Starts a contacts delta round like
    /// [`contacts_delta`](Self::contacts_delta), asking for at most
    /// `max_page_size` contacts per page when given.
    fn contacts_delta_with_page_size(
        folder: Option<&str>,
        select: Option<&str>,
        max_page_size: Option<u32>,
    ) -> MsgraphContactsDeltaResponse {
        msgraph_contacts_delta(IO, auth, user, folder, select, max_page_size)
    }

    /// Follows a contacts delta link like
    /// [`contacts_delta_from_link`](Self::contacts_delta_from_link),
    /// asking for at most `max_page_size` items per page when given.
    fn contacts_delta_from_link_with_page_size(
        link: &str,
        max_page_size: Option<u32>,
    ) -> MsgraphContactsDeltaResponse {
        msgraph_contacts_delta_from_link(IO, auth, link, max_page_size)
    }

    /// Lists the user's calendars ([`msgraph_calendars_list`]).
    fn calendars_list(params: &MsgraphCalendarsListParams<'_>) -> MsgraphCalendarsListResponse {
        msgraph_calendars_list(IO, auth, user, params)
    }

    /// Gets the calendar `id` ([`msgraph_calendar_get`]).
    fn calendar_get(id: &str) -> MsgraphCalendar {
        msgraph_calendar_get(IO, auth, user, id)
    }

    /// Creates a calendar ([`msgraph_calendar_create`]).
    fn calendar_create(calendar: &MsgraphCalendar) -> MsgraphCalendar {
        msgraph_calendar_create(IO, auth, user, calendar)
    }

    /// Patches the calendar `id` ([`msgraph_calendar_update`]).
    fn calendar_update(id: &str, calendar: &MsgraphCalendar) -> MsgraphCalendar {
        msgraph_calendar_update(IO, auth, user, id, calendar)
    }

    /// Deletes the calendar `id` ([`msgraph_calendar_delete`]).
    fn calendar_delete(id: &str) -> MsgraphNoResponse {
        msgraph_calendar_delete(IO, auth, user, id)
    }

    /// Permanently deletes the calendar `id`, past Deleted Items
    /// ([`msgraph_calendar_permanent_delete`]).
    fn calendar_permanent_delete(id: &str) -> MsgraphNoResponse {
        msgraph_calendar_permanent_delete(IO, auth, user, id)
    }

    /// Lists the lone events and series masters of a calendar, the default
    /// one when `calendar` is `None` ([`msgraph_events_list`]).
    fn events_list(
        calendar: Option<&str>,
        params: &MsgraphEventsListParams<'_>,
    ) -> MsgraphEventsListResponse {
        msgraph_events_list(IO, auth, user, calendar, params, None)
    }

    /// Continues an events listing from an `@odata.nextLink`
    /// ([`msgraph_events_list_from_link`]).
    fn events_list_from_link(link: &str) -> MsgraphEventsListResponse {
        msgraph_events_list_from_link(IO, auth, link, None)
    }

    /// Gets the event `id`, selecting `select` and expanding `expand` when
    /// given ([`msgraph_event_get`]).
    fn event_get(id: &str, select: Option<&str>, expand: Option<&str>) -> MsgraphEvent {
        msgraph_event_get(IO, auth, user, id, select, expand)
    }

    /// Creates an event in a calendar, the default one when `calendar` is
    /// `None` ([`msgraph_event_create`]).
    fn event_create(calendar: Option<&str>, event: &MsgraphEvent) -> MsgraphEvent {
        msgraph_event_create(IO, auth, user, calendar, event)
    }

    /// Patches the event `id` ([`msgraph_event_update`]).
    fn event_update(id: &str, event: &MsgraphEvent) -> MsgraphEvent {
        msgraph_event_update(IO, auth, user, id, event)
    }

    /// Deletes the event `id`, the whole series for a series master
    /// ([`msgraph_event_delete`]).
    fn event_delete(id: &str) -> MsgraphNoResponse {
        msgraph_event_delete(IO, auth, user, id)
    }

    /// Lists the instances of the series master `id` within a window
    /// ([`msgraph_event_instances`]).
    fn event_instances(
        id: &str,
        start: &str,
        end: &str,
        params: &MsgraphEventsListParams<'_>,
    ) -> MsgraphEventsListResponse {
        msgraph_event_instances(IO, auth, user, id, start, end, params)
    }

    /// Lists a calendar view, every event expanded within a window
    /// ([`msgraph_calendar_view`]).
    fn calendar_view(
        calendar: Option<&str>,
        start: &str,
        end: &str,
        params: &MsgraphEventsListParams<'_>,
    ) -> MsgraphEventsListResponse {
        msgraph_calendar_view(IO, auth, user, calendar, start, end, params)
    }

    /// Starts a calendar view delta round over a window
    /// ([`msgraph_events_delta`]).
    fn events_delta(calendar: Option<&str>, start: &str, end: &str) -> MsgraphEventsDeltaResponse {
        msgraph_events_delta(IO, auth, user, calendar, start, end, None)
    }

    /// Continues or restarts a calendar view delta round from a link
    /// ([`msgraph_events_delta_from_link`]).
    fn events_delta_from_link(link: &str) -> MsgraphEventsDeltaResponse {
        msgraph_events_delta_from_link(IO, auth, link, None)
    }

    /// Starts a calendar view delta round like
    /// [`events_delta`](Self::events_delta), asking for at most
    /// `max_page_size` events per page when given.
    fn events_delta_with_page_size(
        calendar: Option<&str>,
        start: &str,
        end: &str,
        max_page_size: Option<u32>,
    ) -> MsgraphEventsDeltaResponse {
        msgraph_events_delta(IO, auth, user, calendar, start, end, max_page_size)
    }

    /// Follows a calendar view delta link like
    /// [`events_delta_from_link`](Self::events_delta_from_link), asking
    /// for at most `max_page_size` items per page when given.
    fn events_delta_from_link_with_page_size(
        link: &str,
        max_page_size: Option<u32>,
    ) -> MsgraphEventsDeltaResponse {
        msgraph_events_delta_from_link(IO, auth, link, max_page_size)
    }

    /// Lists the user's To Do task lists ([`msgraph_todo_lists_list`]).
    fn todo_lists_list(params: &MsgraphTodoListsListParams<'_>) -> MsgraphTodoListsListResponse {
        msgraph_todo_lists_list(IO, auth, user, params)
    }

    /// Continues a task lists listing from an `@odata.nextLink`
    /// ([`msgraph_todo_lists_list_from_link`]).
    fn todo_lists_list_from_link(link: &str) -> MsgraphTodoListsListResponse {
        msgraph_todo_lists_list_from_link(IO, auth, link)
    }

    /// Gets the task list `id` ([`msgraph_todo_list_get`]).
    fn todo_list_get(id: &str) -> MsgraphTodoList {
        msgraph_todo_list_get(IO, auth, user, id)
    }

    /// Creates a task list ([`msgraph_todo_list_create`]).
    fn todo_list_create(list: &MsgraphTodoList) -> MsgraphTodoList {
        msgraph_todo_list_create(IO, auth, user, list)
    }

    /// Patches the task list `id` ([`msgraph_todo_list_update`]).
    fn todo_list_update(id: &str, list: &MsgraphTodoList) -> MsgraphTodoList {
        msgraph_todo_list_update(IO, auth, user, id, list)
    }

    /// Deletes the task list `id` and its tasks
    /// ([`msgraph_todo_list_delete`]).
    fn todo_list_delete(id: &str) -> MsgraphNoResponse {
        msgraph_todo_list_delete(IO, auth, user, id)
    }

    /// Starts a task lists delta round ([`msgraph_todo_lists_delta`]).
    fn todo_lists_delta() -> MsgraphTodoListsDeltaResponse {
        msgraph_todo_lists_delta(IO, auth, user, None)
    }

    /// Continues or restarts a task lists delta round from a link
    /// ([`msgraph_todo_lists_delta_from_link`]).
    fn todo_lists_delta_from_link(link: &str) -> MsgraphTodoListsDeltaResponse {
        msgraph_todo_lists_delta_from_link(IO, auth, link, None)
    }

    /// Lists the tasks of the list `list_id`
    /// ([`msgraph_todo_tasks_list`]).
    fn todo_tasks_list(
        list_id: &str,
        params: &MsgraphTodoTasksListParams<'_>,
    ) -> MsgraphTodoTasksListResponse {
        msgraph_todo_tasks_list(IO, auth, user, list_id, params, None)
    }

    /// Continues a tasks listing from an `@odata.nextLink`
    /// ([`msgraph_todo_tasks_list_from_link`]).
    fn todo_tasks_list_from_link(link: &str) -> MsgraphTodoTasksListResponse {
        msgraph_todo_tasks_list_from_link(IO, auth, link, None)
    }

    /// Gets the task `id` of the list `list_id`, selecting `select` and
    /// expanding `expand` when given ([`msgraph_todo_task_get`]).
    fn todo_task_get(
        list_id: &str,
        id: &str,
        select: Option<&str>,
        expand: Option<&str>,
    ) -> MsgraphTodoTask {
        msgraph_todo_task_get(IO, auth, user, list_id, id, select, expand)
    }

    /// Creates a task in the list `list_id` ([`msgraph_todo_task_create`]).
    fn todo_task_create(list_id: &str, task: &MsgraphTodoTask) -> MsgraphTodoTask {
        msgraph_todo_task_create(IO, auth, user, list_id, task)
    }

    /// Patches the task `id` of the list `list_id`
    /// ([`msgraph_todo_task_update`]).
    fn todo_task_update(list_id: &str, id: &str, task: &MsgraphTodoTask) -> MsgraphTodoTask {
        msgraph_todo_task_update(IO, auth, user, list_id, id, task)
    }

    /// Deletes the task `id` of the list `list_id`
    /// ([`msgraph_todo_task_delete`]).
    fn todo_task_delete(list_id: &str, id: &str) -> MsgraphNoResponse {
        msgraph_todo_task_delete(IO, auth, user, list_id, id)
    }

    /// Starts a delta round over the tasks of the list `list_id`, trimmed
    /// to `select` when given ([`msgraph_todo_tasks_delta`]).
    fn todo_tasks_delta(list_id: &str, select: Option<&str>) -> MsgraphTodoTasksDeltaResponse {
        msgraph_todo_tasks_delta(IO, auth, user, list_id, select, None)
    }

    /// Continues or restarts a tasks delta round from a link
    /// ([`msgraph_todo_tasks_delta_from_link`]).
    fn todo_tasks_delta_from_link(link: &str) -> MsgraphTodoTasksDeltaResponse {
        msgraph_todo_tasks_delta_from_link(IO, auth, link, None)
    }

    /// Lists the checklist items of the task `task_id` of the list
    /// `list_id` ([`msgraph_checklist_items_list`]).
    fn checklist_items_list(list_id: &str, task_id: &str) -> MsgraphChecklistItemsListResponse {
        msgraph_checklist_items_list(IO, auth, user, list_id, task_id)
    }

    /// Lists the messages of the whole mailbox, or of the given mail
    /// folder ([`msgraph_messages_list`]).
    fn messages_list(
        folder: Option<&str>,
        params: &MsgraphMessagesListParams<'_>,
    ) -> MsgraphMessagesListResponse {
        msgraph_messages_list(IO, auth, user, folder, params, None)
    }

    /// Gets the message `id`, selecting `select` and expanding `expand`
    /// when given ([`msgraph_message_get`]).
    fn message_get(id: &str, select: Option<&str>, expand: Option<&str>) -> MsgraphMessage {
        msgraph_message_get(IO, auth, user, id, select, expand)
    }

    /// Gets the raw RFC 5322 MIME content of a message by id
    /// ([`msgraph_message_get_raw`]).
    fn message_get_raw(id: &str) -> Vec<u8> {
        msgraph_message_get_raw(IO, auth, user, id)
    }

    /// Creates a draft message from JSON in the Drafts folder, or in the
    /// given mail folder ([`msgraph_message_create`]).
    fn message_create(folder: Option<&str>, message: &MsgraphMessage) -> MsgraphMessage {
        msgraph_message_create(IO, auth, user, folder, message)
    }

    /// Creates a draft message from raw RFC 5322 MIME bytes in the Drafts
    /// folder, or in the given mail folder
    /// ([`msgraph_message_create_mime`]).
    fn message_create_mime(folder: Option<&str>, raw: &[u8]) -> MsgraphMessage {
        msgraph_message_create_mime(IO, auth, user, folder, raw)
    }

    /// Updates a message by id ([`msgraph_message_update`]).
    fn message_update(id: &str, message: &MsgraphMessage) -> MsgraphMessage {
        msgraph_message_update(IO, auth, user, id, message)
    }

    /// Deletes a message by id ([`msgraph_message_delete`]).
    fn message_delete(id: &str) -> MsgraphNoResponse {
        msgraph_message_delete(IO, auth, user, id)
    }

    /// Permanently deletes the message `id`, past Deleted Items
    /// ([`msgraph_message_permanent_delete`]).
    fn message_permanent_delete(id: &str) -> MsgraphNoResponse {
        msgraph_message_permanent_delete(IO, auth, user, id)
    }

    /// Moves a message into a destination folder
    /// ([`msgraph_message_move`]).
    fn message_move(id: &str, destination: &str) -> MsgraphMessage {
        msgraph_message_move(IO, auth, user, id, destination)
    }

    /// Copies a message into a destination folder
    /// ([`msgraph_message_copy`]).
    fn message_copy(id: &str, destination: &str) -> MsgraphMessage {
        msgraph_message_copy(IO, auth, user, id, destination)
    }

    /// Starts a messages delta round over the whole mailbox, or over the
    /// given mail folder ([`msgraph_messages_delta`]).
    fn messages_delta(folder: Option<&str>, select: Option<&str>) -> MsgraphMessagesDeltaResponse {
        msgraph_messages_delta(IO, auth, user, folder, select, None)
    }

    /// Continues a messages delta round from an `@odata.nextLink`, or
    /// starts the next round from a saved `@odata.deltaLink`
    /// ([`msgraph_messages_delta_from_link`]).
    fn messages_delta_from_link(link: &str) -> MsgraphMessagesDeltaResponse {
        msgraph_messages_delta_from_link(IO, auth, link, None)
    }

    /// Starts a messages delta round with the OData options and page size
    /// of `params` ([`msgraph_messages_delta_with_params`]).
    fn messages_delta_with_params(
        folder: Option<&str>,
        params: &MsgraphMessagesDeltaParams<'_>,
    ) -> MsgraphMessagesDeltaResponse {
        msgraph_messages_delta_with_params(IO, auth, user, folder, params)
    }

    /// Follows a messages delta link like
    /// [`messages_delta_from_link`](Self::messages_delta_from_link),
    /// asking for at most `max_page_size` messages per page when given.
    fn messages_delta_from_link_with_page_size(
        link: &str,
        max_page_size: Option<u32>,
    ) -> MsgraphMessagesDeltaResponse {
        msgraph_messages_delta_from_link(IO, auth, link, max_page_size)
    }

    /// Creates a file attachment on a message
    /// ([`msgraph_attachment_create`]).
    fn attachment_create(
        message_id: &str,
        name: &str,
        content: &[u8],
        content_type: Option<&str>,
    ) -> MsgraphAttachment {
        msgraph_attachment_create(IO, auth, user, message_id, name, content, content_type)
    }

    /// Lists the attachments of a message ([`msgraph_attachments_list`]).
    fn attachments_list(message_id: &str) -> MsgraphAttachmentsListResponse {
        msgraph_attachments_list(IO, auth, user, message_id)
    }

    /// Gets the raw content of an attachment
    /// ([`msgraph_attachment_get_raw`]).
    fn attachment_get_raw(message_id: &str, attachment_id: &str) -> Vec<u8> {
        msgraph_attachment_get_raw(IO, auth, user, message_id, attachment_id)
    }

    /// Deletes an attachment of a message ([`msgraph_attachment_delete`]).
    fn attachment_delete(message_id: &str, attachment_id: &str) -> MsgraphNoResponse {
        msgraph_attachment_delete(IO, auth, user, message_id, attachment_id)
    }

    /// Sends an existing draft message by id ([`msgraph_message_send`]).
    fn message_send(id: &str) -> MsgraphNoResponse {
        msgraph_message_send(IO, auth, user, id)
    }

    /// Sends a message described as JSON through the sendMail action
    /// ([`msgraph_mail_send`]).
    fn mail_send(message: &MsgraphMessage, save_to_sent_items: bool) -> MsgraphNoResponse {
        msgraph_mail_send(IO, auth, user, message, save_to_sent_items)
    }

    /// Sends a message given as raw RFC 5322 MIME bytes through the
    /// sendMail action ([`msgraph_mail_send_mime`]).
    fn mail_send_mime(raw: &[u8]) -> MsgraphNoResponse {
        msgraph_mail_send_mime(IO, auth, user, raw)
    }
}

/// Optional settings for [`MsgraphClientStd`].
///
/// The default uses the TLS backend default, resolves the proxy from the
/// environment, addresses `me` and waits [`MSGRAPH_READ_TIMEOUT`] for a
/// read.
#[derive(Clone, Debug)]
pub struct MsgraphClientStdConnectOptions {
    /// How the connections to Graph are secured. ALPN comes from
    /// `tls.rustls.alpn` (see [`MsgraphClientStd::default_alpn`]); an
    /// empty vec skips ALPN.
    pub tls: Tls,
    /// How the connections reach the API: [`Proxy::System`] resolves it
    /// from the environment, [`Proxy::None`] connects directly.
    pub proxy: Proxy,
    /// The mailbox owner: `me`, a user id or a principal name.
    pub user_id: String,
    /// How long a read waits for Graph, `None` waiting for ever.
    ///
    /// Defaults to [`MSGRAPH_READ_TIMEOUT`] (30 s): a server gone silent
    /// fails the request as lost rather than blocking it. It bounds the
    /// connect, the TLS handshake and each write too.
    pub read_timeout: Option<Duration>,
}

impl Default for MsgraphClientStdConnectOptions {
    fn default() -> Self {
        Self {
            tls: Tls::default(),
            proxy: Proxy::default(),
            user_id: String::from("me"),
            read_timeout: Some(MSGRAPH_READ_TIMEOUT),
        }
    }
}

/// Std-blocking Microsoft Graph client: io-http's [`HttpClientStd`],
/// keeping one connection per origin, plus the bearer credential and the
/// mailbox owner.
///
/// Nothing is sent nor opened when it is built: the connection to Graph
/// opens at the first request, and reopens whenever the server closed it.
pub struct MsgraphClientStd {
    http: HttpClientStd,
    /// The bearer credential added to every request.
    pub auth: HttpAuthBearer,
    /// The mailbox owner: `me`, a user id or a principal name.
    pub user_id: String,
}

impl MsgraphClient for MsgraphClientStd {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
    where
        F: Future<Output = Result<T, E>>,
        MsgraphClientError: From<E>,
    {
        let coroutine = async { Ok::<_, HttpClientError>(coroutine.await) };

        match self.http.run(coroutine) {
            Ok(output) => Ok(output?),
            Err(err) => Err(MsgraphClientError::Transport(Box::new(err))),
        }
    }

    fn http_auth(&self) -> &HttpAuthBearer {
        &self.auth
    }

    fn user_id(&self) -> &str {
        &self.user_id
    }
}

impl MsgraphClientStd {
    /// Builds a client sending `token` as its bearer credential, its
    /// connections opened with the TLS and the proxy of `opts` at the
    /// first request.
    pub fn new(token: impl ToString, opts: MsgraphClientStdConnectOptions) -> Self {
        let MsgraphClientStdConnectOptions {
            tls,
            proxy,
            user_id,
            read_timeout,
        } = opts;

        let alpn = tls.rustls.alpn.clone();
        let mut http = HttpClientStd::new(NetHost::new(tls, proxy));
        http.layer().alpn = alpn;
        http.read_timeout = read_timeout;

        Self {
            http,
            auth: HttpAuthBearer::new(token.to_string()),
            user_id,
        }
    }

    /// Default ALPN list for the TLS handshakes: `["http/1.1"]`, which
    /// the client speaks.
    pub fn default_alpn() -> Vec<String> {
        HttpClientStd::default_alpn()
    }

    /// The HTTP client answering the requests: its layer (ALPN, head
    /// limit, probe) and its read timeout are the Graph client's.
    pub fn http(&mut self) -> &mut HttpClientStd {
        &mut self.http
    }
}

impl fmt::Debug for MsgraphClientStd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsgraphClientStd")
            .field("auth", &self.auth)
            .field("user_id", &self.user_id)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use core::{future::Future, mem};

    use alloc::{boxed::Box, string::String, vec, vec::Vec};

    use io_free::net::NetError;
    use io_http::{
        client::HttpClientError,
        coroutine::{HttpOutput, HttpSendError},
        rfc6750::bearer::HttpAuthBearer,
        rfc9110::request::HttpRequest,
    };
    use serde_json::Value;

    use crate::{
        script::*,
        v1::{
            client::{MsgraphClient, MsgraphClientAsync, MsgraphClientError},
            send::MsgraphSendError,
        },
    };

    /// A client answering each request with the next canned reply, and
    /// keeping the requests it was asked.
    struct Scripted {
        replies: Vec<HttpOutput<'static>>,
        requests: Vec<HttpRequest>,
        auth: HttpAuthBearer,
        user_id: String,
    }

    impl Scripted {
        fn new(user_id: &str, replies: Vec<HttpOutput<'static>>) -> Self {
            Self {
                replies,
                requests: Vec::new(),
                auth: HttpAuthBearer::new("t"),
                user_id: user_id.into(),
            }
        }
    }

    impl MsgraphClient for Scripted {
        fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
        where
            F: Future<Output = Result<T, E>>,
            MsgraphClientError: From<E>,
        {
            let run = script(coroutine, mem::take(&mut self.replies));
            let sent = run.sends().into_iter().map(|ask| ask.request.clone());
            self.requests.extend(sent);
            Ok(run.output?)
        }

        fn http_auth(&self) -> &HttpAuthBearer {
            &self.auth
        }

        fn user_id(&self) -> &str {
            &self.user_id
        }
    }

    #[test]
    fn operations_address_the_mailbox_owner_with_the_credential() {
        let reply = ok(br#"{ "id": "AAA", "displayName": "Inbox" }"#);
        let mut client = Scripted::new("alice@example.org", vec![reply]);

        let folder = client.mail_folder_get("inbox").unwrap().response;
        assert_eq!(folder.id, "AAA");

        let [request] = client.requests.try_into().unwrap();
        assert_eq!(
            request.url.as_str(),
            "https://graph.microsoft.com/v1.0/users/alice@example.org/mailFolders/inbox"
        );
        let auth = request
            .headers
            .iter()
            .find(|(name, _)| name == "Authorization");
        assert_eq!(auth.map(|(_, value)| value.as_str()), Some("Bearer t"));
    }

    #[test]
    fn a_page_link_is_followed_with_its_page_size() {
        let reply = ok(br#"{ "value": [1, 2] }"#);
        let mut client = Scripted::new("me", vec![reply]);
        let link = "https://graph.microsoft.com/v1.0/me/messages?$skiptoken=abc";

        let page = client.page_get::<u32>(link, Some(2)).unwrap().response;
        assert_eq!(page.value, [1, 2]);

        let [request] = client.requests.try_into().unwrap();
        assert_eq!(request.url.as_str(), link);
        let prefer = request.headers.iter().find(|(name, _)| name == "Prefer");
        assert_eq!(
            prefer.map(|(_, value)| value.as_str()),
            Some("odata.maxpagesize=2")
        );
    }

    #[test]
    fn a_refused_argument_asks_nothing() {
        let mut client = Scripted::new("..", Vec::new());

        let err = client.me().unwrap_err();
        assert!(matches!(
            err,
            MsgraphClientError::Send(MsgraphSendError::InvalidRequest(_))
        ));
        assert!(client.requests.is_empty());
    }

    #[test]
    fn a_network_failure_is_told_from_a_refusal() {
        let lost = MsgraphSendError::Send(HttpSendError::Net(NetError::Interrupted));
        let err = MsgraphClientError::Send(lost);
        assert!(matches!(
            err.http_send_error(),
            Some(HttpSendError::Net(NetError::Interrupted))
        ));

        let transport = HttpClientError::Send(HttpSendError::Connect(NetError::Interrupted));
        let err = MsgraphClientError::Transport(Box::new(transport));
        assert!(matches!(
            err.http_send_error(),
            Some(HttpSendError::Connect(_))
        ));

        let refused = MsgraphSendError::InvalidRequest("no".into());
        assert!(
            MsgraphClientError::Send(refused)
                .http_send_error()
                .is_none()
        );
    }

    /// An async client whose transport is never reached.
    struct Detached {
        auth: HttpAuthBearer,
    }

    impl MsgraphClientAsync for Detached {
        async fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, MsgraphClientError>
        where
            F: Future<Output = Result<T, E>> + Send,
            T: Send,
            E: Send,
            MsgraphClientError: From<E>,
        {
            drop(coroutine);
            let err = MsgraphSendError::InvalidRequest("detached".into());
            Err(MsgraphClientError::Send(err))
        }

        fn http_auth(&self) -> &HttpAuthBearer {
            &self.auth
        }

        fn user_id(&self) -> &str {
            "me"
        }
    }

    fn assert_send<T: Send>(_: T) {}

    /// The futures of the async twin move onto a spawned task.
    #[test]
    fn async_operations_are_send() {
        let mut client = Detached {
            auth: HttpAuthBearer::new("t"),
        };

        assert_send(client.me());
        assert_send(client.messages_list(None, &Default::default()));
        assert_send(client.batch(&[]));
        assert_send(client.page_get::<Value>("https://graph.microsoft.com/", None));

        let request = crate::v1::send::MsgraphRequest::get(
            &HttpAuthBearer::new("t"),
            "https://graph.microsoft.com/v1.0/me".parse().unwrap(),
        );
        assert_send(MsgraphClientAsync::send::<Value>(&mut client, request));
    }
}
