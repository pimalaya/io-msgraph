//! Microsoft Graph API v1.0.
//!
//! `rest` mirrors the Graph resource tree (`users.*`); `send` is the
//! exchange every coroutine delegates to, one io-http `HttpSend` per
//! request, `page` the page a listing answers and the coroutine following
//! its links, `query` turns a params struct into OData query pairs, and
//! `client` holds the client traits (`client` feature) and the blocking
//! client (`std` feature).

#[cfg(feature = "client")]
pub mod client;
pub mod field;
#[cfg(feature = "client")]
pub mod page;
pub mod query;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
