//! # Microsoft Graph v1.0
//!
//! `rest` mirrors the Graph resource tree (`users.*`), `send` is the
//! exchange every coroutine delegates to, `page` the page a listing answers
//! and the coroutine following its links, `client` the client traits, their
//! options and the blocking client (both `std` feature).

#[cfg(feature = "client")]
pub mod client;
pub mod field;
#[cfg(feature = "client")]
pub mod page;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
