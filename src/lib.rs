#![no_std]
#![deny(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

//! # io-msgraph
//!
//! I/O-free coroutines for the [Microsoft Graph API], on [io-free] and
//! [io-http]: every operation is a plain `async fn` asking io-http's
//! `HttpSend` of its host, whatever the runtime.
//!
//! [Microsoft Graph API]: https://learn.microsoft.com/en-us/graph/api/overview
//! [io-free]: https://docs.rs/io-free
//! [io-http]: https://docs.rs/io-http
//!
//! io-msgraph is the Microsoft Graph sibling of [io-gmail]: same shape
//! (JSON over HTTP), different vendor. Unlike io-gmail, which is scoped
//! to Gmail's mail API, io-msgraph represents the whole Microsoft Graph
//! API: the mail, contacts, calendar and To Do surfaces are covered
//! today, and sibling resources will be added under the same tree over
//! time.
//!
//! [io-gmail]: https://docs.rs/io-gmail
//!
//! ## Layers and features
//!
//! The crate has two of the three standard Pimalaya layers; there is no
//! CLI. The always-present no_std core holds the vocabulary: the
//! resource types, the field selectors, the OData query serializer and
//! the `ical` and `vcard` projections under their own feature. The
//! `client` feature, on by default, adds the I/O-free coroutines, the
//! whole Microsoft Graph REST logic ([`v1::send`], [`v1::page`] and every
//! operation module under [`v1::rest`]), and [`v1::client`]'s
//! `MsgraphClient` and `MsgraphClientAsync` traits, every operation a
//! default method over one `run`, with io-free, io-http, base64-codec,
//! log, secrecy and url. The `std` feature, on by default, adds
//! `MsgraphClientStd`, a blocking client over io-http's, keeping one
//! connection per origin. The crate picks no TLS provider: the
//! application enables one on pimalaya-stream.
//!
//! ## Everything lives under v1
//!
//! The Microsoft Graph API is versioned (`/v1.0/`), so the crate is
//! too: everything lives under [`v1`]. The day a breaking Graph version
//! ships, a sibling module slots in without breaking `v1` consumers.
//!
//! ## The coroutines
//!
//! Every operation is an `async fn` taking an `Io<V>` token whose
//! vocabulary answers io-http's `HttpSend`, then the credential and the
//! arguments of the operation. Who answers it is the application's
//! choice: io-http's layer over io-free's network requests, one
//! connection per origin, or an HTTP stack of its own. Each request
//! carries the default `NetProfile`: a host serving several backends sets
//! the profile of the one whose coroutine it runs.
//!
//! A Graph call is a single HTTP request/response, so every operation is
//! a thin wrapper around one shared exchange, [`v1::send::msgraph_send`]:
//! it sends a [`v1::send::MsgraphRequest`] (the credential, JSON in
//! and out) with one `HttpSend` and parses either the 2xx body or Graph's
//! error envelope into [`v1::send::MsgraphSendError`], whose
//! [`v1::send::MsgraphApiError`] keeps what the answer asks of the
//! caller: the delay of a throttled request, the claims challenge of a
//! 401 and the request id. A redirect is never followed: it fails with
//! its URL, before the credential could reach another origin. The
//! terminal [`v1::send::MsgraphSendOutput`] carries the parsed response
//! and its headers. Empty 2xx bodies (DELETE, sendMail, send draft)
//! deserialize into the [`v1::send::MsgraphNoResponse`] unit marker. The
//! two `$value` endpoints (raw message MIME and raw attachment content)
//! return bytes rather than JSON: they go through
//! [`v1::send::msgraph_send_bytes`], the body held whole.
//!
//! An operation refusing its arguments (an id no path segment can carry,
//! a link off the Graph origin, an empty batch) completes with
//! [`v1::send::MsgraphSendError::InvalidRequest`] before asking
//! anything. A coroutine asks nothing but HTTP: the wait a throttled
//! answer asks for (`Retry-After`) is the caller's.
//!
//! ## Naming
//!
//! Public items follow `<Domain><Target><Verb><Ext>`: the domain is
//! `Msgraph`, the target-verb pair mirrors the REST operation
//! (`msgraph_mail_folder_create` for creating a mail folder,
//! `msgraph_contact_list` for listing contacts) and the extension
//! distinguishes companions (`Params`, `Response`, `Error`). Pure data
//! resources omit the verb (`MsgraphMessage`, `MsgraphContact`); the
//! target is omitted when the verb applies to the whole exchange
//! ([`v1::send::msgraph_send`]). An operation continuing from a link
//! Graph issued ends in `_from_link`.
//!
//! ## Module layout
//!
//! [`v1::rest`] mirrors the Graph reference. The mail, contacts,
//! calendar and To Do surfaces hang off the users resource, so they live
//! under [`v1::rest::users`], with each sub-resource a directory and each
//! operation a file named after it: mail_folders (list, get, create,
//! update, delete, move, copy, child_folders), messages (list, get,
//! get_raw, create, create_mime, update, delete, move, copy, send,
//! delta, attachments), contact_folders (list, get, create, update,
//! delete, child_folders), contacts (list, get, create, update,
//! delete, delta), calendars (list, get, create, update, delete), events
//! (list, get, create, update, delete, instances, calendar_view, delta),
//! todo lists (list, get, create, update, delete, delta) and their tasks
//! (list, get, create, update, delete, delta, checklist_items), and the
//! sendMail action (JSON and MIME form). JSON batching lives at
//! the API root, under [`v1::rest::batch`]. A reader who knows the
//! reference knows where to look.
//!
//! Domain types mirror the Graph schema. Full-resource bodies double as
//! create and update bodies thanks to `skip_serializing_if` on every
//! optional field; contact fields, and the recipients and categories of
//! a message, use the [`v1::field::MsgraphField`] tri-state to
//! distinguish a field left out of a PATCH body from one explicitly
//! cleared. List operations take borrowed `*Params` structs whose fields
//! rename to the OData system query options (`$top`, `$select`,
//! `$filter` among others), flattened into query pairs by io-http's
//! `http_query_serialize`, a no_std serde serializer. Every
//! listing and delta round answers a [`v1::page::MsgraphPage`], and
//! [`v1::page::msgraph_page_get`] follows the link it carries, one
//! `HttpSend` per page, which has to stay on the Graph origin.
//!
//! ## Authentication
//!
//! io-msgraph does no OAuth itself: the Graph API only accepts OAuth
//! 2.0 bearer tokens, so the credential is the whole `Authorization`
//! header value, `Bearer` and the access token, held as a
//! `SecretString`, and minting or refreshing it is the caller's
//! responsibility. The
//! base URL is fixed ([`v1::send::MSGRAPH_API_BASE`]); the mailbox
//! owner is addressed by [`v1::send::user_path`], which yields `me` for
//! the authenticated user or `users/{id}` for an explicit user id or
//! principal name (Graph rejects `users/me`).
//!
//! ## Logging
//!
//! Coroutines pair a `debug!` lifecycle line with one `trace!` per
//! input variable, and a `debug!` plus `trace!("out: ...")` when they
//! complete; the crate never logs above `debug!`. The body a request
//! sends is never logged, at any level: a coroutine traces the ids its
//! request names, the exchange the body length. A URL is logged through
//! io-http's `HttpUrlLog`: its userinfo marked, its query values (the
//! token of a link Graph issued among them) redacted behind their keys.
//!
//! ## Example
//!
//! A host answering `HttpSend` with an HTTP stack of its own:
//!
//! ```rust
//! use std::pin::pin;
//!
//! use io_free::{
//!     buffer::ReadBufferNone,
//!     io::Io,
//!     pump::{Pump, PumpState},
//! };
//! use io_http::{
//!     coroutine::{Http, HttpOutput, HttpSendError, HttpSendParams, HttpYield},
//!     rfc9110::{response::HttpResponse, status::HttpStatusCode},
//! };
//! use io_msgraph::v1::rest::users::get::msgraph_user_get;
//! use secrecy::SecretString;
//!
//! /// The platform's own HTTP stack.
//! fn platform_send(
//!     params: HttpSendParams,
//! ) -> Result<HttpResponse, HttpSendError> {
//!     assert_eq!(params.request.url.path(), "/v1.0/me");
//!     let body = r#"{ "id": "U1", "userPrincipalName": "a@example.org" }"#;
//!
//!     Ok(HttpResponse {
//!         status: HttpStatusCode(200),
//!         version: "HTTP/1.1".into(),
//!         headers: Vec::new(),
//!         body: body.as_bytes().to_vec(),
//!     })
//! }
//!
//! let http_auth = SecretString::from("Bearer token");
//! let coroutine = pin!(msgraph_user_get(Io::<Http>::new(), &http_auth, "me"));
//! let mut pump = Pump::<Http, _, _>::new(coroutine, ReadBufferNone::default());
//!
//! let out = loop {
//!     match pump.resume() {
//!         PumpState::Yielded {
//!             request: HttpYield::Send(params),
//!             answer,
//!         } => answer.reply(HttpOutput::Send(platform_send(params))),
//!         PumpState::Yielded { .. } => unreachable!("no stream asked"),
//!         PumpState::Complete(out) => break out.unwrap(),
//!     }
//! };
//!
//! let upn = out.response.user_principal_name.as_deref();
//! assert_eq!(upn, Some("a@example.org"));
//! ```

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(all(test, feature = "client"))]
mod script;
pub mod v1;
