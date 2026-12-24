//! What can go wrong. None of it ever holds a token, a header or the text of an answer.

use std::fmt;

#[derive(Debug)]
pub enum Error {
    SignedOut,
    /// The code for signing in is too old.
    CodeExpired,
    /// The listener refused in the browser.
    Denied,
    Network,
    Status(u16),
    /// Spotify's own words for what is wrong with a query.
    Query(String),
    /// The answer is not what it should be.
    Answer(&'static str),
    File(std::io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SignedOut => f.write_str("signed out"),
            Self::CodeExpired => f.write_str("the code has expired"),
            Self::Denied => f.write_str("refused"),
            Self::Network => f.write_str("no connection"),
            Self::Status(code) => write!(f, "HTTP {code}"),
            Self::Query(message) => f.write_str(message),
            Self::Answer(what) => write!(f, "unexpected answer: {what}"),
            Self::File(kind) => write!(f, "file: {kind}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    /// The original names the address, and an address can hold a token.
    fn from(e: reqwest::Error) -> Self {
        match e.status() {
            Some(status) => Self::Status(status.as_u16()),
            None if e.is_decode() => Self::Answer("not readable"),
            None => Self::Network,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        Self::Answer("not JSON")
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::File(e.kind())
    }
}
