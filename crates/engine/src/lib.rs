//! beMAIL's mail engine, shared by the desktop apps and (through UniFFI) Android.

pub mod api;
mod auth;
mod calendar;
pub mod colour;
mod compose;
mod discover;
mod engine;
pub mod fit;
mod imap;
mod mime;
mod mutf7;
mod net;
mod pop3;
mod secrets;
mod sender;
mod smtp;
mod store;

pub use api::*;
pub use calendar::api::*;
pub use engine::{AddStep, Engine, EngineOptions};
#[cfg(all(feature = "keychain", not(target_os = "android")))]
pub use secrets::KeychainSecrets;
pub use secrets::MemorySecrets;
pub use sender::INTERRUPTED as SEND_INTERRUPTED;
