//! Asks Spotify for what the pages show, and changes the listener's library.

use crate::catalog::*;
use crate::error::Error;
use crate::parse;
use crate::proto;
use crate::session::{operations, Session};
use crate::spelling;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde_json::{json, Value};
use std::time::Duration;

const QUERIES: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const SPCLIENT: &str = "https://spclient.wg.spotify.com";
const TRIES: u32 = 3;
/// Search never goes further than this.
const SEARCH_END: usize = 1000;
/// Best matches of all kinds, for the list below the search field.
const BEST: usize = 20;
/// Songs of a playlist, or of Liked Songs, in one request.
pub const TRACKS: usize = 500;
/// In the first request while somebody waits for them: a short answer comes sooner.
pub const FIRST_TRACKS: usize = 100;
/// Songs that are asked for one by one, at the same time.
const AT_ONCE: usize = 6;

/// The one client for everything, so that connections are shared.
pub fn client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            // Fails only if it was set before. The other provider needs more tools to build.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .pool_idle_timeout(Duration::from_secs(60))
                .build()
                .expect("the settings are fixed")
        })
        .clone()
}

/// Where an entry goes in a playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Top,
    Bottom,
    Before(String),
    After(String),
}

impl Place {
    fn json(&self) -> Value {
        match self {
            Self::Top => json!({ "moveType": "TOP_OF_PLAYLIST", "fromUid": null }),
            Self::Bottom => json!({ "moveType": "BOTTOM_OF_PLAYLIST", "fromUid": null }),
            Self::Before(uid) => json!({ "moveType": "BEFORE_UID", "fromUid": uid }),
            Self::After(uid) => json!({ "moveType": "AFTER_UID", "fromUid": uid }),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    session: Session,
    queries: String,
    spclient: String,
}

impl Api {
    pub fn new(session: Session) -> Self {
        Self { http: client(), session, queries: QUERIES.into(), spclient: SPCLIENT.into() }
    }

    #[cfg(test)]
    fn at(session: Session, address: &str) -> Self {
        Self { http: client(), session, queries: format!("{address}/query"), spclient: address.into() }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Sends with a token. A token that is refused is refreshed once, and what is only a hitch of
    /// the network or the server is tried again.
    async fn send(&self, again: bool, build: impl Fn(&reqwest::Client) -> RequestBuilder) -> Result<Response, Error> {
        let headers = &operations()["headers"];
        let mut refreshed = false;
        let mut tried = 0;
        loop {
            tried += 1;
            let token = self.session.token().await?;
            let mut request = build(&self.http).bearer_auth(&token);
            for name in ["User-Agent", "App-Platform", "Spotify-App-Version"] {
                request = request.header(name, headers[name].as_str().unwrap_or_default());
            }
            let answer = request.send().await;
            let more = again && tried < TRIES;
            let mut pause = Duration::from_millis(400 * u64::from(tried));
            match answer {
                Ok(r) if r.status() == StatusCode::UNAUTHORIZED && !refreshed => {
                    refreshed = true;
                    self.session.refresh(&token).await?;
                    continue;
                }
                Ok(r) if r.status().is_success() => return Ok(r),
                Ok(r) if more && (r.status().is_server_error() || r.status() == StatusCode::TOO_MANY_REQUESTS) => {
                    let asked = r.headers().get("retry-after").and_then(|h| h.to_str().ok()?.parse().ok()).map(Duration::from_secs);
                    if let Some(asked) = asked {
                        if asked > Duration::from_secs(10) {
                            return Err(Error::Status(r.status().as_u16()));
                        }
                        pause = pause.max(asked);
                    }
                }
                Ok(r) => return Err(Error::Status(r.status().as_u16())),
                Err(_) if more => {}
                Err(e) => return Err(e.into()),
            }
            tokio::time::sleep(pause).await;
        }
    }

    async fn ask(&self, operation: &str, variables: Value, again: bool) -> Result<(Value, Option<Error>), Error> {
        let hash = operations()["hashes"][operation].as_str().ok_or(Error::Answer("unknown query"))?;
        let body = json!({ "variables": variables, "operationName": operation,
            "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } } });
        let answer = self.send(again, |http| http.post(&self.queries).header("Accept", "application/json").json(&body)).await?;
        let mut answer: Value = answer.json().await?;
        let messages: Vec<&str> = answer["errors"].as_array().into_iter().flatten().map(|e| e["message"].as_str().unwrap_or("?")).collect();
        let trouble = (!messages.is_empty()).then(|| Error::Query(messages.join("; ")));
        Ok((answer["data"].take(), trouble))
    }

    async fn query(&self, operation: &str, variables: Value) -> Result<Value, Error> {
        match self.ask(operation, variables, true).await? {
            (_, Some(trouble)) => Err(trouble),
            (data, None) => Ok(data),
        }
    }

    /// Changes are not sent twice: the first may have arrived.
    async fn change(&self, operation: &str, variables: Value) -> Result<Value, Error> {
        match self.ask(operation, variables, false).await? {
            (_, Some(trouble)) => Err(trouble),
            (data, None) => Ok(data),
        }
    }

    async fn spclient(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Error> {
        let again = method == Method::GET;
        let url = format!("{}{path}", self.spclient);
        let answer = self
            .send(again, |http| {
                let request = http.request(method.clone(), &url).header("Accept", "application/json");
                match body {
                    Some(body) => request.json(body),
                    None => request,
                }
            })
            .await?;
        let bytes = answer.bytes().await?;
        if bytes.is_empty() { Ok(Value::Null) } else { Ok(serde_json::from_slice(&bytes)?) }
    }

    // The listener.

    pub async fn account(&self) -> Result<Account, Error> {
        let account = parse::account(&self.query("profileAttributes", json!({})).await?);
        let account = match account {
            Some(account) => account,
            None => {
                let answer: Value = self.send(true, |http| http.get("https://api.spotify.com/v1/me")).await?.json().await?;
                let username = answer["id"].as_str().filter(|i| !i.is_empty()).ok_or(Error::Answer("no user name"))?;
                let name = answer["display_name"].as_str().unwrap_or(username);
                Account { username: username.into(), name: name.into(), avatar: ImageSet::default() }
            }
        };
        self.session.set_username(&account.username);
        Ok(account)
    }

    pub async fn plan(&self) -> Result<Plan, Error> {
        Ok(parse::plan(&self.query("accountAttributes", json!({})).await?))
    }

    // Pages.

    /// `chip` is empty for everything. `zone` is an IANA name such as `Europe/Kyiv`.
    pub async fn home(&self, chip: &str, zone: &str) -> Result<Home, Error> {
        let zone = if zone.is_empty() { "UTC" } else { zone };
        let variables = json!({ "includeHomeChapterVideoCards": false, "homeEndUserIntegration": "INTEGRATION_DESKTOP", "timeZone": zone,
            "sp_t": "", "facet": chip, "sectionItemsLimit": 10, "includeEpisodeContentRatingsV2": false });
        let (data, trouble) = self.ask("home", variables, true).await?;
        let home = parse::home(&data);
        // One broken section shouldn't take the whole page along.
        match trouble {
            Some(trouble) if home.sections.is_empty() => Err(trouble),
            _ => Ok(home),
        }
    }

    pub async fn browse(&self) -> Result<Vec<Section>, Error> {
        let variables = json!({ "pagePagination": { "offset": 0, "limit": 10 }, "sectionPagination": { "offset": 0, "limit": 99 },
            "browseEndUserIntegration": "INTEGRATION_DESKTOP" });
        Ok(parse::browse(&self.query("browseAll", variables).await?))
    }

    /// Spotify may know a name only in Latin letters, so Cyrillic ones are asked for in both.
    pub async fn search(&self, term: &str) -> Result<SearchResults, Error> {
        let Some(other) = spelling::other(term) else { return self.search_as(term).await };
        match tokio::join!(self.search_as(term), self.search_as(&other)) {
            (Ok(own), Ok(latin)) => Ok(both_spellings(own, latin, term)),
            (Err(_), Ok(one)) if !one.is_empty() => Ok(one),
            (own, _) => own,
        }
    }

    async fn search_as(&self, term: &str) -> Result<SearchResults, Error> {
        match self.search_with(term, BEST).await {
            // More than Spotify's own program asks for might be refused.
            Err(Error::Query(_) | Error::Status(400)) => self.search_with(term, 5).await,
            answer => answer,
        }
    }

    async fn search_with(&self, term: &str, best: usize) -> Result<SearchResults, Error> {
        let mut variables = search_variables(term, 0, 30);
        variables["numberOfTopResults"] = best.into();
        for (name, value) in [("isPrefix", Value::Null), ("sectionFilters", json!(["GENERIC"])), ("clientFeatures", json!([]))] {
            variables[name] = value;
        }
        let (data, trouble) = self.ask("searchDesktop", variables, true).await?;
        let found = SearchResults { term: term.into(), ..parse::search(&data) };
        // One broken group shouldn't take the others along.
        match trouble {
            Some(trouble) if found.is_empty() => Err(trouble),
            _ => Ok(found),
        }
    }

    pub async fn search_more(&self, term: &str, kind: SearchKind, offset: usize) -> Result<Page<Card>, Error> {
        let limit = 50.min(SEARCH_END.saturating_sub(offset));
        if limit == 0 {
            return Ok(Page { total: offset, ..Default::default() });
        }
        let operation = match kind {
            SearchKind::Tracks => "searchTracks",
            SearchKind::Albums => "searchAlbums",
            SearchKind::Artists => "searchArtists",
            SearchKind::Playlists => "searchPlaylists",
            SearchKind::Users => "searchUsers",
            SearchKind::Podcasts => "searchPodcasts",
            SearchKind::Audiobooks => "searchAudiobooks",
            SearchKind::Episodes => "searchFullEpisodes",
            SearchKind::Authors => "searchAuthors",
        };
        let mut page = parse::search_page(&self.query(operation, search_variables(term, offset, limit)).await?, kind, offset);
        page.next = page.next.filter(|n| *n < SEARCH_END);
        Ok(page)
    }

    pub async fn recent_searches(&self) -> Result<Vec<Card>, Error> {
        let variables = json!({ "limit": 50, "includeAuthors": true, "includeEpisodeContentRatingsV2": false });
        Ok(parse::recent_searches(&self.query("recentSearches", variables).await?))
    }

    pub async fn remember_search(&self, uri: &str, keep: bool) -> Result<(), Error> {
        let (operation, field) = if keep { ("saveRecentSearches", "saveToRecentSearches") } else { ("removeRecentSearches", "removeFromRecentSearches") };
        let data = self.change(operation, json!({ "uris": [uri] })).await?;
        if data[field]["__typename"] == "GenericError" {
            return Err(Error::Query(data[field]["message"].as_str().unwrap_or("?").into()));
        }
        Ok(())
    }

    pub async fn track(&self, uri: &str) -> Result<Track, Error> {
        parse::single_track(&self.query("getTrack", json!({ "uri": uri })).await?).ok_or(Error::Answer("no song"))
    }

    /// Several songs, in the order of `uris`. `None` for those that did not come.
    pub async fn tracks(&self, uris: &[String]) -> Vec<Option<Track>> {
        use futures_util::StreamExt;
        futures_util::stream::iter(uris.to_vec()).map(|uri| async move { self.track(&uri).await.ok() }).buffered(AT_ONCE).collect().await
    }

    pub async fn credits(&self, uri: &str) -> Result<Credits, Error> {
        Ok(parse::credits(&self.query("queryTrackCreditsGroupedModal", json!({ "trackUri": uri })).await?))
    }

    pub async fn canvas(&self, uri: &str) -> Result<Option<Canvas>, Error> {
        Ok(parse::canvas(&self.query("canvas", json!({ "trackUri": uri })).await?))
    }

    pub async fn album(&self, uri: &str, offset: usize) -> Result<Album, Error> {
        let (data, trouble) = self.ask("getAlbum", json!({ "uri": uri, "locale": "", "offset": offset, "limit": 50 }), true).await?;
        match (parse::album(&data, offset), trouble) {
            (Some(album), Some(trouble)) if album.tracks.items.is_empty() => Err(trouble),
            (Some(album), _) => Ok(album),
            (None, trouble) => Err(trouble.unwrap_or(Error::Answer("no album"))),
        }
    }

    pub async fn playlist(&self, uri: &str, offset: usize, limit: usize) -> Result<Playlist, Error> {
        let variables = json!({ "uri": uri, "offset": offset, "limit": limit, "enableWatchFeedEntrypoint": false, "includeEpisodeContentRatingsV2": false });
        let data = self.query("fetchPlaylist", variables).await?;
        parse::playlist(&data, offset, &self.session.username()).ok_or(Error::Answer("no playlist"))
    }

    pub async fn liked_songs(&self, offset: usize, limit: usize) -> Result<Page<Track>, Error> {
        let trouble = match self.query("fetchLibraryTracks", json!({ "offset": offset, "limit": limit })).await {
            Ok(data) => match parse::liked_songs(&data, offset) {
                Some(page) => return Ok(page),
                None => Error::Answer("no songs"),
            },
            Err(e) => e,
        };
        // The same songs are also a playlist.
        self.playlist(LIKED_SONGS_PLAYLIST, offset, limit).await.map(|p| p.tracks).map_err(|_| trouble)
    }

    pub async fn artist(&self, uri: &str) -> Result<Artist, Error> {
        let variables = json!({ "uri": uri, "locale": "", "preReleaseV2": false, "includeMusicVideoPreviews": false });
        let mut artist = parse::artist(&self.query("queryArtistOverview", variables).await?).ok_or(Error::Answer("no artist"))?;
        // The overview has only the best known ones.
        artist.more_releases = Some(0);
        Ok(artist)
    }

    pub async fn discography(&self, uri: &str, offset: usize) -> Result<Page<Release>, Error> {
        let data = self.query("queryArtistDiscographyAll", json!({ "uri": uri, "offset": offset, "limit": 50 })).await?;
        Ok(parse::discography(&data, offset))
    }

    pub async fn show(&self, uri: &str) -> Result<Show, Error> {
        let variables = json!({ "uri": uri, "includeContentCapabilityTrait": false, "includeEpisodeContentRatingsV2": false });
        parse::show(&self.query("queryShowMetadataV2", variables).await?).ok_or(Error::Answer("no podcast"))
    }

    pub async fn episodes(&self, show: &Show, offset: usize) -> Result<Page<Episode>, Error> {
        let operation = if show.is_book { "queryBookChapters" } else { "queryPodcastEpisodes" };
        let variables = json!({ "uri": show.uri, "offset": offset, "limit": 50, "includeEpisodeContentRatingsV2": false });
        Ok(parse::episodes(&self.query(operation, variables).await?, offset))
    }

    pub async fn episode(&self, uri: &str) -> Result<Episode, Error> {
        let data = self.query("getEpisodeOrChapter", json!({ "uri": uri, "includeEpisodeContentRatingsV2": false })).await?;
        parse::single_episode(&data).ok_or(Error::Answer("no episode"))
    }

    pub async fn recents(&self, offset: usize) -> Result<Page<Recent>, Error> {
        let data = self.query("recents", json!({ "uris": ["spotify:list:recents:page"], "offset": offset, "limit": 50 })).await?;
        Ok(parse::recents(&data, offset))
    }

    // The library.

    /// The whole library, or what is in `folder`.
    pub async fn library(&self, folder: Option<&str>) -> Result<Vec<LibraryItem>, Error> {
        let (mut items, mut offset) = (Vec::new(), 0);
        loop {
            let variables = json!({ "filters": null, "order": null, "textFilter": null,
                "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "PRERELEASES_V2", "EVENTS"],
                "limit": 100, "offset": offset, "flatten": false, "expandedFolders": null, "folderUri": folder, "includeFoldersWhenFlattening": true });
            let page = parse::library(&self.query("libraryV3", variables).await?, offset).ok_or(Error::Answer("no library"))?;
            items.extend(page.items);
            match page.next.filter(|n| *n > offset) {
                Some(next) => offset = next,
                None => return Ok(items),
            }
        }
    }

    /// In the order of `uris`.
    pub async fn are_saved(&self, uris: &[String]) -> Result<Vec<bool>, Error> {
        let mut saved = Vec::with_capacity(uris.len());
        for part in uris.chunks(50) {
            let mut found = parse::saved(&self.query("areEntitiesInLibrary", json!({ "uris": part })).await?);
            found.resize(part.len(), false);
            saved.extend(found);
        }
        Ok(saved)
    }

    pub async fn save(&self, uris: &[String], keep: bool) -> Result<(), Error> {
        let mut variables = json!({ "libraryItemUris": uris });
        if keep {
            variables["interactionId"] = Value::Null;
        }
        self.change(if keep { "addToLibrary" } else { "removeFromLibrary" }, variables).await.map(drop)
    }

    pub async fn pin(&self, uri: &str, pin: bool) -> Result<(), Error> {
        self.change(if pin { "pinLibraryItem" } else { "unpinLibraryItem" }, json!({ "pinnableItemUri": uri })).await.map(drop)
    }

    pub async fn is_following(&self, user: &str) -> Result<bool, Error> {
        let data = self.query("isFollowingUsers", json!({ "uris": [user] })).await?;
        Ok(data["users"][0]["following"] == true)
    }

    pub async fn follow(&self, user: &str, follow: bool) -> Result<(), Error> {
        let name = user.strip_prefix("spotify:user:").unwrap_or(user);
        self.change(if follow { "followUsers" } else { "unfollowUsers" }, json!({ "usernames": [name] })).await.map(drop)
    }

    // Playlists.

    pub async fn add_to_playlist(&self, playlist: &str, uris: &[String], place: &Place) -> Result<(), Error> {
        for part in in_order(uris, place) {
            let variables = json!({ "playlistUri": playlist, "playlistItemUris": part, "newPosition": place.json(), "interactionId": null });
            self.change("addToPlaylist", variables).await?;
        }
        Ok(())
    }

    pub async fn remove_from_playlist(&self, playlist: &str, uids: &[String]) -> Result<(), Error> {
        self.change("removeFromPlaylist", json!({ "playlistUri": playlist, "uids": uids })).await.map(drop)
    }

    pub async fn move_in_playlist(&self, playlist: &str, uids: &[String], place: &Place) -> Result<(), Error> {
        self.change("moveItemsInPlaylist", json!({ "playlistUri": playlist, "uids": uids, "newPosition": place.json() })).await.map(drop)
    }

    fn rootlist(&self) -> String {
        format!("/playlist/v2/user/{}/rootlist", encode(&self.session.username()))
    }

    async fn operations(&self, path: &str, ops: Value, revision: Option<&Value>) -> Result<(), Error> {
        let mut body = json!({ "deltas": [{ "ops": ops, "info": { "source": { "client": "WEBPLAYER" } } }],
            "wantResultingRevisions": false, "wantSyncResult": false, "nonces": [] });
        if let Some(revision) = revision {
            body["baseRevision"] = revision.clone();
        }
        self.spclient(Method::POST, &format!("{path}/changes"), Some(&body)).await.map(drop)
    }

    /// Creates a playlist at the top of the library and gives its address.
    pub async fn create_playlist(&self, name: &str) -> Result<String, Error> {
        let answer = self.spclient(Method::POST, "/playlist/v2/playlist", Some(&json!({ "ops": [rename_op(name, None)] }))).await?;
        let uri = answer["uri"].as_str().filter(|u| u.starts_with("spotify:playlist:")).ok_or(Error::Answer("no playlist"))?.to_owned();
        self.operations(&self.rootlist(), json!([add_op(&uri, json!({ "addFirst": true }))]), None).await?;
        Ok(uri)
    }

    pub async fn edit_playlist(&self, uri: &str, name: &str, description: &str) -> Result<(), Error> {
        let id = uri.rsplit(':').next().unwrap_or_default();
        self.operations(&format!("/playlist/v2/playlist/{}", encode(id)), json!([rename_op(name, Some(description))]), None).await
    }

    /// Also how a listener deletes an own playlist.
    pub async fn remove_playlist(&self, uri: &str) -> Result<(), Error> {
        self.operations(&self.rootlist(), json!([remove_op(uri)]), None).await
    }

    pub async fn create_folder(&self, name: &str) -> Result<(), Error> {
        let id = random_hex();
        let start = add_op(&format!("spotify:start-group:{id}:{}", form_encode(name)), json!({ "addFirst": true }));
        let after = json!({ "addAfterItem": { "uri": format!("spotify:start-group:{id}"), "attributes": {} } });
        self.operations(&self.rootlist(), json!([start, add_op(&format!("spotify:end-group:{id}"), after)]), None).await
    }

    async fn markers(&self) -> Result<(Vec<String>, Value), Error> {
        let mut answer = self.spclient(Method::GET, &format!("{}?format=json", self.rootlist()), None).await?;
        let items = answer["contents"]["items"].as_array().ok_or(Error::Answer("no list"))?;
        let uris = items.iter().map(|i| i["uri"].as_str().unwrap_or_default().to_owned()).collect();
        Ok((uris, answer["revision"].take()))
    }

    /// Removes a folder with what is in it.
    pub async fn remove_folder(&self, folder: &str) -> Result<(), Error> {
        let (uris, revision) = self.markers().await?;
        let (from, to) = folder_range(&uris, folder).ok_or(Error::Answer("no such folder"))?;
        let op = json!({ "kind": "REM", "rem": { "fromIndex": from, "length": to - from + 1 } });
        self.operations(&self.rootlist(), json!([op]), Some(&revision)).await
    }

    /// The name is part of the start marker, so the marker is replaced. A temporary one holds its
    /// place meanwhile.
    pub async fn rename_folder(&self, folder: &str, name: &str) -> Result<(), Error> {
        let (uris, _) = self.markers().await?;
        let (from, _) = folder_range(&uris, folder).ok_or(Error::Answer("no such folder"))?;
        let id = folder.rsplit(':').next().unwrap_or_default();
        let (old, new, holder) = (&uris[from], format!("spotify:start-group:{id}:{}", form_encode(name)), random_hex());
        let place = |uri: String| json!({ "addBeforeItem": { "uri": uri, "attributes": {} } });
        let after = json!({ "addAfterItem": { "uri": format!("spotify:start-group:{holder}"), "attributes": {} } });
        let temporary = format!("spotify:start-group:{holder}:x");
        let ops = json!([
            add_op(&temporary, place(format!("spotify:start-group:{id}"))),
            remove_op(old),
            add_op(&new, after),
            remove_op(&temporary),
        ]);
        self.operations(&self.rootlist(), ops, None).await
    }

    /// Moves a playlist into a folder, or out of all folders to the top.
    pub async fn move_playlist(&self, uri: &str, folder: Option<&str>) -> Result<(), Error> {
        let mut to = match folder.and_then(|f| f.rsplit(':').next()) {
            Some(id) => json!({ "addAfterItem": { "uri": format!("spotify:start-group:{id}"), "attributes": {} } }),
            None => json!({ "addFirst": true }),
        };
        to["items"] = json!([{ "uri": uri, "attributes": {} }]);
        self.operations(&self.rootlist(), json!([{ "kind": "MOV", "mov": to }]), None).await
    }

    /// The page of a person.
    pub async fn profile(&self, user: &str) -> Result<Profile, Error> {
        let url = format!("{}/user-profile-view/v3/profile/{}?playlist_limit=12&artist_limit=12&episode_limit=0", self.spclient, encode(user));
        let answer = self.send(true, |http| http.get(&url).header("Accept", "application/x-protobuf")).await?.bytes().await?;
        parse::profile(&answer).ok_or(Error::Answer("profile"))
    }

    // The DJ. The rest of it is in `dj`.

    pub(crate) async fn dj_page(&self, path: &str) -> Result<Value, Error> {
        self.spclient(Method::GET, path, None).await
    }

    pub(crate) async fn dj_sound(&self, body: Vec<u8>) -> Result<Vec<u8>, Error> {
        const MOST: usize = 8 << 20;
        let url = format!("{}/client-tts/v1/fulfill", self.spclient);
        let mut answer = self
            .send(true, |http| http.post(&url).header("Content-Type", "application/x-protobuf").timeout(Duration::from_secs(10)).body(body.clone()))
            .await?;
        let mut out = Vec::new();
        while let Some(part) = answer.chunk().await? {
            if out.len() + part.len() > MOST {
                return Err(Error::Answer("sound"));
            }
            out.extend_from_slice(&part);
        }
        Ok(out)
    }

    // Other devices. The rest of it is in `connect`.

    async fn connect_answer(&self, build: impl Fn(&reqwest::Client, &str) -> RequestBuilder) -> Result<Vec<u8>, Error> {
        let base = format!("{}/connect-state/v1", self.spclient);
        let answer = self.send(false, |http| build(http, &base).timeout(Duration::from_secs(8))).await?;
        Ok(answer.bytes().await?.to_vec())
    }

    pub(crate) async fn connect_register(&self, own: &str, connection: &str) -> Result<Vec<u8>, Error> {
        let body = crate::connect::registration(own);
        self.connect_answer(|http, base| {
            http.put(format!("{base}/devices/{}", encode(own))).header("X-Spotify-Connection-Id", connection).header("Content-Type", "application/x-protobuf").body(body.clone())
        })
        .await
    }

    pub(crate) async fn connect_cluster(&self, own: &str) -> Result<Vec<u8>, Error> {
        self.connect_answer(|http, base| http.get(format!("{base}/cluster?device_id={}", encode(own))).header("Accept", "application/x-protobuf")).await
    }

    pub(crate) async fn connect_leave(&self, own: &str) -> Result<(), Error> {
        self.connect_answer(|http, base| http.delete(format!("{base}/devices/{}", encode(own)))).await.map(drop)
    }

    pub(crate) async fn connect_json(&self, put: bool, path: &str, body: &Value) -> Result<(), Error> {
        self.connect_answer(|http, base| http.request(if put { Method::PUT } else { Method::POST }, format!("{base}{path}")).json(body)).await.map(drop)
    }

    // What belongs to a song.

    /// Songs that go on after the end of `context`.
    pub async fn autoplay(&self, context: &str, last: &str) -> Result<Vec<String>, Error> {
        let url = format!("{}/context-resolve/v1/autoplay", self.spclient);
        let body = [proto::text(1, context), proto::text(2, last)].concat();
        let answer = self
            .send(true, |http| http.post(&url).header("Accept", "application/json").header("Content-Type", "application/x-protobuf").body(body.clone()))
            .await?;
        let answer: Value = answer.json().await?;
        let tracks = answer["pages"].as_array().into_iter().flatten().flat_map(|p| p["tracks"].as_array().into_iter().flatten());
        Ok(tracks.filter_map(|t| t["uri"].as_str()).filter(|u| u.starts_with("spotify:track:")).map(str::to_owned).collect())
    }

    /// Spotify's own lyrics as they come, or `None` when it has none.
    pub async fn lyrics(&self, uri: &str) -> Result<Option<Value>, Error> {
        let Some(id) = uri.strip_prefix("spotify:track:") else { return Ok(None) };
        let path = format!("/color-lyrics/v2/track/{}?format=json&vocalRemoval=false&market=from_token", encode(id));
        match self.spclient(Method::GET, &path, None).await {
            Ok(answer) => Ok(Some(answer)),
            // 403 comes for accounts without Premium.
            Err(Error::Status(403 | 404)) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// What Spotify found for the words as they were typed, with the artists of that name that it only
/// knows in Latin letters.
fn both_spellings(mut own: SearchResults, latin: SearchResults, term: &str) -> SearchResults {
    if own.is_empty() {
        return latin;
    }
    let wanted = spelling::Wanted::new(term);
    let fits = |c: &Card| wanted.is_in(&c.title) || wanted.is_in(&c.subtitle);
    if let Some(best) = latin.best.first().filter(|c| c.kind == Kind::Artist && spelling::same(&c.title, term)) {
        if !own.best.first().is_some_and(fits) {
            own.best.retain(|c| c.uri != best.uri);
            own.best.insert(0, best.clone());
        }
    }
    let known = own.group(SearchKind::Artists);
    let new: Vec<Card> = latin.group(SearchKind::Artists).iter().filter(|c| wanted.is_in(&c.title) && known.iter().all(|k| k.uri != c.uri)).cloned().collect();
    own.added = new.len();
    if new.is_empty() {
        return own;
    }
    match own.groups.iter_mut().find(|g| g.0 == SearchKind::Artists) {
        Some((_, page)) => {
            page.total += new.len();
            page.items.splice(0..0, new);
        }
        None => {
            let at = own.groups.iter().take_while(|g| g.0 == SearchKind::Tracks).count();
            own.groups.insert(at, (SearchKind::Artists, Page { total: new.len(), items: new, next: None }));
        }
    }
    own
}

fn search_variables(term: &str, offset: usize, limit: usize) -> Value {
    json!({ "searchTerm": term, "offset": offset, "limit": limit, "numberOfTopResults": 5, "includeAudiobooks": true,
        "includeArtistHasConcertsField": false, "includePreReleases": true, "includeAlbumPreReleases": false, "includeAuthors": true,
        "includeEpisodeContentRatingsV2": false })
}

/// Parts of 100. At the top and after a song the last part has to go first, to end up last.
fn in_order<'a>(uris: &'a [String], place: &Place) -> Vec<&'a [String]> {
    let mut parts: Vec<_> = uris.chunks(100).collect();
    if matches!(place, Place::Top | Place::After(_)) {
        parts.reverse();
    }
    parts
}

fn add_op(uri: &str, place: Value) -> Value {
    let mut add = place;
    add["items"] = json!([{ "uri": uri, "attributes": { "timestamp": crate::session::now_ms().to_string() } }]);
    json!({ "kind": "ADD", "add": add })
}

fn remove_op(uri: &str) -> Value {
    json!({ "kind": "REM", "rem": { "itemsAsKey": true, "items": [{ "uri": uri }] } })
}

fn rename_op(name: &str, description: Option<&str>) -> Value {
    let mut new = json!({ "values": { "name": name } });
    match description {
        // An empty text would be refused.
        Some("") => new["noValue"] = json!(["LIST_DESCRIPTION"]),
        Some(text) => new["values"]["description"] = text.into(),
        None => {}
    }
    json!({ "kind": "UPDATE_LIST_ATTRIBUTES", "updateListAttributes": { "newAttributes": new } })
}

/// Indexes of the start and the end marker of a folder.
fn folder_range(uris: &[String], folder: &str) -> Option<(usize, usize)> {
    let id = folder.rsplit(':').next().filter(|id| !id.is_empty())?;
    let from = uris.iter().position(|u| u.strip_prefix("spotify:start-group:").is_some_and(|r| r.split(':').next() == Some(id)))?;
    let to = uris.iter().position(|u| u.strip_prefix("spotify:end-group:") == Some(id))?;
    (from < to).then_some((from, to))
}

fn random_hex() -> String {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0; 8];
    // Without randomness from the system nothing else here would work either.
    SystemRandom::new().fill(&mut bytes).expect("the system gives random numbers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// For a part of an address.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
    }
    out
}

/// For the name of a folder.
fn form_encode(text: &str) -> String {
    encode(text).replace("%20", "+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_server::FakeServer;

    async fn api(answers: Vec<(u16, &'static str)>) -> (Api, FakeServer, tempfile::TempDir) {
        let server = FakeServer::start(answers).await;
        let dir = tempfile::tempdir().unwrap();
        let session = Session::at(client(), server.address(), dir.path().join("session.json"));
        session.pretend("made-up-token", "mira");
        (Api::at(session, &server.address()), server, dir)
    }

    fn sent(server: &FakeServer, index: usize) -> Value {
        serde_json::from_str(server.requests()[index].split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    #[test]
    fn every_query_has_its_hash() {
        let source = include_str!("api.rs");
        let hashes = operations()["hashes"].as_object().unwrap();
        for (name, hash) in hashes {
            assert_eq!(hash.as_str().unwrap().len(), 64, "{name}");
            assert!(source.contains(&format!("\"{name}\"")), "{name} is never asked");
        }
        assert!(operations()["login"]["client_id"].is_string());
    }

    #[tokio::test]
    async fn a_refused_token_is_refreshed_once() {
        let (api, server, _dir) = api(vec![
            (401, ""),
            (200, r#"{"access_token":"fresh","refresh_token":"r2","expires_in":3600}"#),
            (200, r#"{"data":{"me":{"account":{"product":"premium"}}}}"#),
            (401, ""),
            (200, r#"{"access_token":"fresher","expires_in":3600}"#),
            (401, ""),
        ]).await;
        assert_eq!(api.plan().await.unwrap(), Plan::Premium);
        let requests = server.requests();
        assert!(requests[0].to_lowercase().contains("authorization: bearer made-up-token") && requests[2].contains("fresh"));
        assert!(requests[0].to_lowercase().contains("app-platform: win32"));
        assert!(matches!(api.plan().await, Err(Error::Status(401))));
        assert_eq!(server.requests().len(), 6);
    }

    #[tokio::test]
    async fn questions_are_repeated_and_changes_are_not() {
        let (api, server, _dir) = api(vec![(502, ""), (200, r#"{"data":{"me":{"account":{"product":"free"}}}}"#), (502, "")]).await;
        assert_eq!(api.plan().await.unwrap(), Plan::Free);
        assert!(matches!(api.save(&["spotify:track:a".into()], true).await, Err(Error::Status(502))));
        assert_eq!(server.requests().len(), 3);
        assert_eq!(sent(&server, 2)["variables"], json!({ "libraryItemUris": ["spotify:track:a"], "interactionId": null }));
    }

    #[tokio::test]
    async fn errors_inside_a_good_answer() {
        let (api, _server, _dir) = api(vec![
            (200, r#"{"errors":[{"message":"one"},{"message":"two"}],"data":null}"#),
            (200, r#"{"errors":[{"message":"part"}],"data":{"albumUnion":{"uri":"spotify:album:9","name":"X","tracksV2":{"totalCount":1,"items":[{"track":{"uri":"spotify:track:a","name":"Song"}}]}}}}"#),
        ]).await;
        assert!(matches!(api.plan().await, Err(Error::Query(m)) if m == "one; two"));
        assert_eq!(api.album("spotify:album:9", 0).await.unwrap().tracks.items.len(), 1);
    }

    #[tokio::test]
    async fn the_library_is_read_to_its_end() {
        let (api, server, _dir) = api(vec![
            (200, r#"{"data":{"me":{"libraryV3":{"totalCount":2,"items":[{"item":{"_uri":"spotify:playlist:a","data":{"__typename":"Playlist","name":"A"}}}]}}}}"#),
            (200, r#"{"data":{"me":{"libraryV3":{"totalCount":2,"items":[{"item":{"_uri":"spotify:playlist:b","data":{"__typename":"Playlist","name":"B"}}}]}}}}"#),
        ]).await;
        assert_eq!(api.library(None).await.unwrap().len(), 2);
        assert_eq!(sent(&server, 1)["variables"]["offset"], 1);
    }

    #[tokio::test]
    async fn liked_songs_come_from_the_playlist_if_need_be() {
        let (api, _server, _dir) = api(vec![
            (200, r#"{"errors":[{"message":"gone"}]}"#),
            (200, r#"{"data":{"playlistV2":{"__typename":"Playlist","name":"Liked","content":{"totalCount":1,"items":[{"uid":"1","itemV2":{"data":{"__typename":"Track","uri":"spotify:track:a","name":"Song"}}}]}}}}"#),
        ]).await;
        assert_eq!(api.liked_songs(0, TRACKS).await.unwrap().items[0].title, "Song");
    }

    #[test]
    fn an_artist_known_in_latin_letters_is_found_in_cyrillic() {
        let card = |kind, id: &str, title: &str| Card { kind, uri: format!("spotify:x:{id}"), title: title.into(), ..Default::default() };
        let found = |best: Vec<Card>, artists: Vec<Card>, term: &str| {
            let groups = if artists.is_empty() { vec![] } else { vec![(SearchKind::Artists, Page { total: artists.len(), items: artists, next: None })] };
            SearchResults { best, groups, term: term.into(), added: 0 }
        };
        let star = card(Kind::Artist, "1", "LOBODA");
        let latin = found(vec![star.clone()], vec![star.clone(), card(Kind::Artist, "2", "Lobo")], "loboda");
        // Nothing for the Cyrillic word: all of the other answer, and its pages go on in Latin.
        let all = both_spellings(SearchResults::default(), latin.clone(), "лобода");
        assert_eq!((all.best[0].title.as_str(), all.term.as_str(), all.added), ("LOBODA", "loboda", 0));
        // Something else came: the artist goes first.
        let other = card(Kind::Artist, "3", "Somebody");
        let all = both_spellings(found(vec![other.clone()], vec![other.clone()], "лобода"), latin.clone(), "лобода");
        assert_eq!((all.best[0].title.as_str(), all.best.len(), all.added, all.term.as_str()), ("LOBODA", 2, 1, "лобода"));
        assert_eq!(all.group(SearchKind::Artists).iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["LOBODA", "Somebody"]);
        // A song of that name was the best match and stays it.
        let song = card(Kind::Track, "4", "Лобода");
        let all = both_spellings(found(vec![song], vec![], "лобода"), latin.clone(), "лобода");
        assert_eq!((all.best[0].title.as_str(), all.group(SearchKind::Artists).len()), ("Лобода", 1));
        // Spotify knew it already: nothing twice.
        let all = both_spellings(latin.clone(), latin, "лобода");
        assert_eq!((all.best.len(), all.group(SearchKind::Artists).len(), all.added), (1, 2, 0));
    }

    #[tokio::test]
    async fn cyrillic_words_are_asked_for_in_both_alphabets() {
        const FOUND: &str = r#"{"data":{"searchV2":{"artists":{"totalCount":1,"items":[{"data":{"__typename":"Artist","uri":"spotify:artist:1","profile":{"name":"LOBODA"}}}]}}}}"#;
        let (api, server, _dir) = api(vec![(200, FOUND), (200, FOUND), (200, FOUND)]).await;
        assert_eq!(api.search("Лобода").await.unwrap().group(SearchKind::Artists)[0].title, "LOBODA");
        let mut terms = [0, 1].map(|i| sent(&server, i)["variables"]["searchTerm"].as_str().unwrap().to_owned());
        terms.sort();
        assert_eq!(terms, ["loboda", "Лобода"]);
        api.search("loboda").await.unwrap();
        assert_eq!(server.requests().len(), 3, "once for Latin letters");
    }

    #[tokio::test]
    async fn fewer_best_matches_when_many_are_refused() {
        const NO: &str = r#"{"errors":[{"message":"too many"}],"data":null}"#;
        const FOUND: &str = r#"{"data":{"searchV2":{"albumsV2":{"totalCount":1,"items":[{"data":{"__typename":"Album","uri":"spotify:album:1","name":"X"}}]}}}}"#;
        let (api, server, _dir) = api(vec![(200, NO), (200, FOUND), (200, NO), (200, NO)]).await;
        assert_eq!(api.search("x").await.unwrap().group(SearchKind::Albums).len(), 1);
        assert_eq!([0, 1].map(|i| sent(&server, i)["variables"]["numberOfTopResults"].as_u64().unwrap()), [20, 5]);
        assert!(api.search("y").await.is_err());
    }

    #[tokio::test]
    async fn several_songs_at_once() {
        const SONG: &str = r#"{"data":{"trackUnion":{"__typename":"Track","uri":"spotify:track:a","name":"Song"}}}"#;
        let (api, server, _dir) = api(vec![(200, SONG), (404, ""), (200, SONG)]).await;
        let uris: Vec<String> = ["a", "b", "c"].map(|n| format!("spotify:track:{n}")).into();
        let songs = api.tracks(&uris).await;
        assert_eq!((songs.len(), songs.iter().flatten().count(), server.requests().len()), (3, 2, 3));
    }

    #[tokio::test]
    async fn folders_are_renamed_and_removed_by_their_markers() {
        const LIST: &str = r#"{"revision":"rev","contents":{"items":[{"uri":"spotify:playlist:a"},{"uri":"spotify:start-group:00ff:Old+name"},{"uri":"spotify:playlist:b"},{"uri":"spotify:end-group:00ff"}]}}"#;
        let (api, server, _dir) = api(vec![(200, LIST), (200, ""), (200, LIST), (200, "")]).await;
        api.remove_folder("spotify:user:mira:folder:00ff").await.unwrap();
        let body = sent(&server, 1);
        assert_eq!(body["deltas"][0]["ops"][0]["rem"], json!({ "fromIndex": 1, "length": 3 }));
        assert_eq!(body["baseRevision"], "rev");
        api.rename_folder("spotify:user:mira:folder:00ff", "Нове ім'я 1").await.unwrap();
        let ops = sent(&server, 3)["deltas"][0]["ops"].clone();
        assert_eq!(ops.as_array().unwrap().iter().map(|o| o["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["ADD", "REM", "ADD", "REM"]);
        assert_eq!(ops[1]["rem"]["items"][0]["uri"], "spotify:start-group:00ff:Old+name");
        let new = ops[2]["add"]["items"][0]["uri"].as_str().unwrap();
        assert!(new.starts_with("spotify:start-group:00ff:%D0%9D") && new.ends_with("+1"), "{new}");
        assert!(server.requests()[0].starts_with("GET /playlist/v2/user/mira/rootlist?format=json"));
    }

    #[test]
    fn small_parts_of_requests() {
        assert_eq!(proto::text(1, "ab"), [0x0a, 2, b'a', b'b']);
        let long = proto::text(2, &"x".repeat(300));
        assert_eq!((long[..3].to_vec(), long.len()), (vec![0x12, 0xac, 0x02], 303));
        assert_eq!(encode("a b/ї"), "a%20b%2F%D1%97");
        assert_eq!(rename_op("N", Some(""))["updateListAttributes"]["newAttributes"], json!({ "values": { "name": "N" }, "noValue": ["LIST_DESCRIPTION"] }));
        let uris: Vec<String> = (0..150).map(|i| i.to_string()).collect();
        assert_eq!(in_order(&uris, &Place::Top)[0][0], "100");
        assert_eq!(in_order(&uris, &Place::Bottom)[0][0], "0");
    }
}
