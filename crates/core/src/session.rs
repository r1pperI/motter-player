//! Signing in with a code (RFC 8628), and the tokens that come from it.
//!
//! Tokens never get into logs, errors or debug output.

use crate::error::Error;
use crate::{secret, user_data};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zeroize::Zeroize;

const ACCOUNTS: &str = "https://accounts.spotify.com";
const PURPOSE: &str = "session-v1";
/// Refreshed when less than this is left.
const MARGIN_MS: u64 = 60_000;

/// The values of `docs/operations.json`, which is the only place they are written down.
pub(crate) fn operations() -> &'static Value {
    static OPERATIONS: OnceLock<Value> = OnceLock::new();
    OPERATIONS.get_or_init(|| serde_json::from_str(include_str!("../../../docs/operations.json")).expect("checked by a test"))
}

fn login(name: &str) -> &'static str {
    operations()["login"][name].as_str().unwrap_or_default()
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_ms: u64,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub username: String,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens")
            .field("access_token", &self.access_token.len())
            .field("refresh_token", &self.refresh_token.len())
            .field("expires_at_ms", &self.expires_at_ms)
            .finish_non_exhaustive()
    }
}

impl Drop for Tokens {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    scope: String,
}

/// What the listener needs to sign in.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct DeviceCode {
    device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: String,
    #[serde(default = "five_minutes")]
    pub expires_in: u64,
    #[serde(default = "five_seconds")]
    interval: u64,
}

fn five_minutes() -> u64 {
    300
}
fn five_seconds() -> u64 {
    5
}

impl std::fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceCode").field("expires_in", &self.expires_in).finish_non_exhaustive()
    }
}

impl DeviceCode {
    /// The page to open. Only one of Spotify's own.
    pub fn page(&self) -> Option<&str> {
        let ours = |u: &&str| {
            let host = u.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default();
            host == "spotify.com" || host.ends_with(".spotify.com")
        };
        [self.verification_uri_complete.as_str(), self.verification_uri.as_str()].into_iter().find(ours)
    }
}

/// What an answer to the question "signed in yet?" means.
#[derive(Debug, PartialEq, Eq)]
enum Poll {
    Done,
    Wait,
    SlowDown,
    Expired,
    Denied,
    Failed,
}

fn poll(status: StatusCode, body: &[u8]) -> Poll {
    if status.is_success() {
        return Poll::Done;
    }
    if status.is_server_error() || matches!(status.as_u16(), 408 | 429) {
        return Poll::Wait;
    }
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    match body["error"].as_str().unwrap_or_default() {
        "authorization_pending" => Poll::Wait,
        "slow_down" => Poll::SlowDown,
        "expired_token" => Poll::Expired,
        "access_denied" => Poll::Denied,
        _ => Poll::Failed,
    }
}

/// The signed-in session. All copies are the same one.
#[derive(Clone)]
pub struct Session {
    http: reqwest::Client,
    accounts: String,
    path: PathBuf,
    tokens: Arc<RwLock<Option<Tokens>>>,
    /// Held while refreshing, so that only one asks and the others take what it got.
    refreshing: Arc<tokio::sync::Mutex<()>>,
}

impl Session {
    /// Goes on with the stored session, if there is one.
    pub fn open(http: reqwest::Client) -> Self {
        Self::at(http, ACCOUNTS.into(), user_data::data_dir().join("session.json"))
    }

    pub(crate) fn at(http: reqwest::Client, accounts: String, path: PathBuf) -> Self {
        let stored = std::fs::read(&path).ok().and_then(|sealed| secret::unprotect(&sealed, PURPOSE).ok());
        let tokens = stored.and_then(|plain| serde_json::from_slice::<Tokens>(&plain).ok()).filter(|t| !t.refresh_token.is_empty());
        Self { http, accounts, path, tokens: Arc::new(RwLock::new(tokens)), refreshing: Arc::default() }
    }

    #[cfg(test)]
    pub(crate) fn pretend(&self, token: &str, username: &str) {
        let expires_at_ms = now_ms() + 3_600_000;
        let t = Tokens { access_token: token.into(), refresh_token: "made-up".into(), expires_at_ms, scope: String::new(), username: username.into() };
        *self.tokens.write().unwrap() = Some(t);
    }

    fn read(&self) -> Option<Tokens> {
        self.tokens.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_signed_in(&self) -> bool {
        self.tokens.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn username(&self) -> String {
        self.read().map(|t| t.username.clone()).unwrap_or_default()
    }

    pub fn set_username(&self, username: &str) {
        let mut tokens = self.tokens.write().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = tokens.as_mut().filter(|t| t.username != username) {
            t.username = username.to_owned();
            let _ = self.store(t);
        }
    }

    fn store(&self, tokens: &Tokens) -> std::io::Result<()> {
        let plain = zeroize::Zeroizing::new(serde_json::to_vec(tokens)?);
        user_data::write_whole(&self.path, &secret::protect(&plain, PURPOSE)?)
    }

    pub fn sign_out(&self) {
        // Under the lock, so that a refresh that ends right now can't bring the file back.
        let mut tokens = self.tokens.write().unwrap_or_else(|e| e.into_inner());
        *tokens = None;
        let _ = std::fs::remove_file(&self.path);
    }

    /// Begins signing in.
    pub async fn request_code(&self) -> Result<DeviceCode, Error> {
        let form = [("client_id", login("client_id")), ("scope", login("scopes"))];
        let answer = self.http.post(format!("{}/oauth2/device/authorize", self.accounts)).form(&form).send().await?;
        if !answer.status().is_success() {
            return Err(Error::Status(answer.status().as_u16()));
        }
        Ok(answer.json().await?)
    }

    /// Waits until the listener confirmed the code. Drop the future to give up.
    pub async fn wait_for(&self, code: &DeviceCode) -> Result<(), Error> {
        let end = Instant::now() + Duration::from_secs(code.expires_in);
        let mut pause = Duration::from_secs(code.interval.clamp(1, 60));
        let form = [
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", &code.device_code),
            ("client_id", login("client_id")),
        ];
        loop {
            tokio::time::sleep(pause).await;
            if Instant::now() >= end {
                return Err(Error::CodeExpired);
            }
            let Ok(answer) = self.http.post(format!("{}/api/token", self.accounts)).form(&form).send().await else { continue };
            let status = answer.status();
            let Ok(body) = answer.bytes().await else { continue };
            match poll(status, &body) {
                Poll::Done => return self.accept(serde_json::from_slice(&body)?),
                Poll::Wait => {}
                Poll::SlowDown => pause += Duration::from_secs(5),
                Poll::Expired => return Err(Error::CodeExpired),
                Poll::Denied => return Err(Error::Denied),
                Poll::Failed => return Err(Error::Status(status.as_u16())),
            }
        }
    }

    fn accept(&self, answer: TokenAnswer) -> Result<(), Error> {
        if answer.refresh_token.is_empty() {
            return Err(Error::Answer("no refresh token"));
        }
        let fresh = Tokens {
            access_token: answer.access_token,
            refresh_token: answer.refresh_token,
            expires_at_ms: now_ms() + answer.expires_in * 1000,
            scope: answer.scope,
            username: String::new(),
        };
        self.store(&fresh)?;
        *self.tokens.write().unwrap_or_else(|e| e.into_inner()) = Some(fresh);
        Ok(())
    }

    /// A token that is good for a request.
    pub async fn token(&self) -> Result<String, Error> {
        let t = self.read().ok_or(Error::SignedOut)?;
        if now_ms() + MARGIN_MS < t.expires_at_ms { Ok(t.access_token.clone()) } else { self.refresh(&t.access_token).await }
    }

    /// Gets a new token in place of `used`, unless somebody else already did.
    pub async fn refresh(&self, used: &str) -> Result<String, Error> {
        let _only_one = self.refreshing.lock().await;
        let old = self.read().ok_or(Error::SignedOut)?;
        if old.access_token != used {
            return Ok(old.access_token.clone());
        }
        let form = [("grant_type", "refresh_token"), ("refresh_token", &old.refresh_token), ("client_id", login("client_id"))];
        let answer = self.http.post(format!("{}/api/token", self.accounts)).form(&form).send().await?;
        let status = answer.status();
        let body = answer.bytes().await?;
        if !status.is_success() {
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            // Revoked, for example with "Sign out everywhere". Anything else may pass.
            if status.is_client_error() && body["error"] == "invalid_grant" {
                self.replace(&old, None);
                return Err(Error::SignedOut);
            }
            return Err(Error::Status(status.as_u16()));
        }
        let mut answer: TokenAnswer = serde_json::from_slice(&body)?;
        let fresh = Tokens {
            access_token: std::mem::take(&mut answer.access_token),
            refresh_token: if answer.refresh_token.is_empty() { old.refresh_token.clone() } else { std::mem::take(&mut answer.refresh_token) },
            expires_at_ms: now_ms() + answer.expires_in * 1000,
            scope: if answer.scope.is_empty() { old.scope.clone() } else { std::mem::take(&mut answer.scope) },
            username: old.username.clone(),
        };
        let token = fresh.access_token.clone();
        if self.replace(&old, Some(fresh)) { Ok(token) } else { Err(Error::SignedOut) }
    }

    /// `false` when the listener signed out or changed the account meanwhile.
    fn replace(&self, old: &Tokens, new: Option<Tokens>) -> bool {
        let mut tokens = self.tokens.write().unwrap_or_else(|e| e.into_inner());
        if tokens.as_ref().is_none_or(|t| t.refresh_token != old.refresh_token) {
            return false;
        }
        match &new {
            Some(fresh) => {
                let _ = self.store(fresh);
            }
            None => {
                let _ = std::fs::remove_file(&self.path);
            }
        }
        *tokens = new;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_server::FakeServer;

    fn session(server: &FakeServer, dir: &std::path::Path) -> Session {
        Session::at(crate::api::client(), server.address(), dir.join("session.json"))
    }

    fn put(s: &Session, access: &str, refresh: &str, expires_at_ms: u64) {
        let t = Tokens { access_token: access.into(), refresh_token: refresh.into(), expires_at_ms, scope: "a".into(), username: "mira".into() };
        s.store(&t).unwrap();
        *s.tokens.write().unwrap() = Some(t);
    }

    #[test]
    fn the_answers_while_waiting() {
        let error = |name: &str| format!(r#"{{"error":"{name}"}}"#);
        for (status, body, expected) in [
            (200, String::new(), Poll::Done),
            (400, error("authorization_pending"), Poll::Wait),
            (400, error("slow_down"), Poll::SlowDown),
            (400, error("expired_token"), Poll::Expired),
            (400, error("access_denied"), Poll::Denied),
            (400, error("invalid_client"), Poll::Failed),
            (429, String::new(), Poll::Wait),
            (503, "<html>".into(), Poll::Wait),
        ] {
            assert_eq!(poll(StatusCode::from_u16(status).unwrap(), body.as_bytes()), expected, "{status} {body}");
        }
    }

    #[test]
    fn tokens_stay_out_of_debug_output() {
        let t = Tokens { access_token: "made-up-access".into(), refresh_token: "made-up-refresh".into(), expires_at_ms: 0, scope: String::new(), username: String::new() };
        let text = format!("{t:?}");
        assert!(!text.contains("made-up") && text.contains("14") && text.contains("15"), "{text}");
    }

    #[test]
    fn only_pages_of_spotify_are_opened() {
        let code = |uri: &str| DeviceCode { device_code: "d".into(), user_code: "ABCD".into(), verification_uri: "https://spotify.com/pair".into(), verification_uri_complete: uri.into(), expires_in: 300, interval: 5 };
        assert_eq!(code("https://accounts.spotify.com/x?code=1").page(), Some("https://accounts.spotify.com/x?code=1"));
        for bad in ["", "https://evil.example/spotify.com", "https://spotify.com.evil.example/", "http://spotify.com/"] {
            assert_eq!(code(bad).page(), Some("https://spotify.com/pair"), "{bad}");
        }
    }

    #[tokio::test]
    async fn signing_in_stores_an_encrypted_session() {
        let server = FakeServer::start(vec![
            (200, r#"{"device_code":"dev","user_code":"ABCD-EFGH","verification_uri":"https://spotify.com/pair","expires_in":30,"interval":1}"#),
            (400, r#"{"error":"authorization_pending"}"#),
            (200, r#"{"access_token":"made-up-one","refresh_token":"made-up-two","expires_in":3600,"scope":"s"}"#),
        ]).await;
        let dir = tempfile::tempdir().unwrap();
        let s = session(&server, dir.path());
        assert!(!s.is_signed_in() && matches!(s.token().await, Err(Error::SignedOut)));
        let code = s.request_code().await.unwrap();
        assert_eq!(code.user_code, "ABCD-EFGH");
        s.wait_for(&code).await.unwrap();
        assert_eq!(s.token().await.unwrap(), "made-up-one");
        s.set_username("mira");
        let file = std::fs::read(dir.path().join("session.json")).unwrap();
        assert!(!file.windows(7).any(|w| w == b"made-up"));
        let again = session(&server, dir.path());
        assert_eq!((again.token().await.unwrap().as_str(), again.username().as_str()), ("made-up-one", "mira"));
        again.sign_out();
        assert!(!dir.path().join("session.json").exists());
    }

    #[tokio::test]
    async fn many_ask_and_one_refreshes() {
        let server = FakeServer::start(vec![(200, r#"{"access_token":"new","refresh_token":"r2","expires_in":3600}"#)]).await;
        let dir = tempfile::tempdir().unwrap();
        let s = session(&server, dir.path());
        put(&s, "old", "r1", 0);
        let all = futures_util::future::join_all((0..5).map(|_| s.token())).await;
        assert!(all.into_iter().all(|t| t.unwrap() == "new"));
        assert_eq!(server.requests().len(), 1);
        assert!(server.requests()[0].contains("refresh_token=r1"));
        let stored = session(&server, dir.path()).read().unwrap();
        assert_eq!((stored.refresh_token.as_str(), stored.username.as_str(), stored.scope.as_str()), ("r2", "mira", "a"));
    }

    #[tokio::test]
    async fn a_revoked_session_ends_and_a_failing_server_does_not_end_it() {
        let server = FakeServer::start(vec![(503, ""), (400, r#"{"error":"invalid_grant"}"#)]).await;
        let dir = tempfile::tempdir().unwrap();
        let s = session(&server, dir.path());
        put(&s, "old", "r1", 0);
        assert!(matches!(s.token().await, Err(Error::Status(503))) && s.is_signed_in());
        assert!(matches!(s.token().await, Err(Error::SignedOut)) && !s.is_signed_in());
        assert!(!dir.path().join("session.json").exists());
    }

    #[test]
    fn a_refresh_after_signing_out_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let s = Session::at(crate::api::client(), String::new(), dir.path().join("session.json"));
        put(&s, "a", "r1", 0);
        let old = s.read().unwrap();
        s.sign_out();
        assert!(!s.replace(&old, Some(old.clone())) && !s.is_signed_in());
        put(&s, "b", "other account", 0);
        assert!(!s.replace(&old, None) && s.is_signed_in());
    }
}
