//! Everything that is neither sound nor drawing.

pub mod api;
pub mod brand;
pub mod catalog;
pub mod connect;
pub mod discord;
pub mod dj;
pub mod error;
#[cfg(test)]
mod fake_server;
pub mod lyrics;
pub mod parse;
pub mod pictures;
pub mod proto;
pub mod secret;
pub mod session;
pub mod soloist_install;
pub mod soloist_key;
pub mod spelling;
pub mod update;
pub mod user_data;
