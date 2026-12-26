//! # Microsoft Graph v1.0
//!
//! `rest` mirrors the Graph resource tree (`users.*`), `send` is the
//! exchange every coroutine delegates to, `page` the page a listing answers
//! and the coroutine following its links, `client` the commands extending
//! io-free's runners and the session they are lent.

#[cfg(feature = "client")]
pub mod client;
pub mod field;
#[cfg(feature = "client")]
pub mod page;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
