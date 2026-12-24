//! What Spotify's catalog and the listener's library consist of.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSource {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// The same picture in several sizes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSet {
    pub sources: Vec<ImageSource>,
}

impl ImageSet {
    pub fn one(url: impl Into<String>) -> Self {
        Self { sources: vec![ImageSource { url: url.into(), width: None, height: None }] }
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// The smallest file that is sharp at `side` pixels, or the largest one there is.
    pub fn for_side(&self, side: u32) -> Option<&str> {
        let enough = self.sources.iter().filter(|s| s.width.is_some_and(|w| w >= side)).min_by_key(|s| s.width);
        enough.map(|s| s.url.as_str()).or_else(|| self.largest())
    }

    pub fn largest(&self) -> Option<&str> {
        // Without a size it is the only file, or the original.
        self.sources.iter().max_by_key(|s| s.width.unwrap_or(u32::MAX)).map(|s| s.url.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistRef {
    pub uri: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumRef {
    pub uri: String,
    pub name: String,
}

/// A line the DJ says instead of a song.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Narration {
    pub ssml: String,
    pub provider: String,
    pub voice: String,
}

/// A song, an episode or a chapter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub uri: String,
    /// Tells apart the entries of a playlist, where a song can be twice.
    pub uid: String,
    pub title: String,
    pub artist_names: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_ms: u64,
    pub art: ImageSet,
    pub playable: bool,
    pub explicit: bool,
    pub plays: Option<u64>,
    pub number: u32,
    pub disc: u32,
    /// ISO 8601, empty when unknown.
    pub added_at: String,
    pub narration: Option<Narration>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Track,
    Album,
    Artist,
    Playlist,
    LikedSongs,
    YourEpisodes,
    Folder,
    Show,
    Audiobook,
    Episode,
    User,
    Genre,
    Author,
    #[default]
    Other,
}

impl Kind {
    pub fn of_uri(uri: &str) -> Self {
        if uri == LIKED_SONGS || uri.ends_with(":collection") || uri == LIKED_SONGS_PLAYLIST {
            return Self::LikedSongs;
        }
        if uri == YOUR_EPISODES_PLAYLIST {
            return Self::YourEpisodes;
        }
        let parts: Vec<&str> = uri.split(':').collect();
        match parts.as_slice() {
            ["spotify", "user", _, "folder", _] => Self::Folder,
            ["spotify", "user", _, "playlist", _] => Self::Playlist,
            ["spotify", kind, _, ..] => match *kind {
                "track" => Self::Track,
                "album" | "prerelease" => Self::Album,
                "artist" => Self::Artist,
                "playlist" => Self::Playlist,
                "show" => Self::Show,
                "audiobook" => Self::Audiobook,
                "episode" | "chapter" => Self::Episode,
                "user" => Self::User,
                "genre" | "page" | "section" => Self::Genre,
                "author" => Self::Author,
                _ => Self::Other,
            },
            _ => Self::Other,
        }
    }

    /// People are shown in round pictures.
    pub fn is_round(self) -> bool {
        matches!(self, Self::Artist | Self::User | Self::Author)
    }
}

pub const LIKED_SONGS: &str = "spotify:collection:tracks";
pub const LIKED_SONGS_PLAYLIST: &str = "spotify:playlist:37i9dQZF1F5p3rmiWPIYgZ";
pub const YOUR_EPISODES_PLAYLIST: &str = "spotify:playlist:37i9dQZF1FgnTBfUlzkeKt";

pub fn liked_songs_cover() -> ImageSet {
    let source = |side: u32| ImageSource {
        url: format!("https://misc.scdn.co/liked-songs/liked-songs-{side}.png"),
        width: Some(side),
        height: Some(side),
    };
    ImageSet { sources: vec![source(300), source(640)] }
}

/// Anything that is shown as a cover with a name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub kind: Kind,
    pub uri: String,
    pub title: String,
    pub subtitle: String,
    pub art: ImageSet,
    /// `0xRRGGBB`
    pub color: Option<u32>,
    /// Filled for songs and episodes, so that they can be played at once.
    pub track: Option<Box<Track>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub uri: String,
    pub title: String,
    pub subtitle: String,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chip {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Home {
    pub greeting: String,
    pub chips: Vec<Chip>,
    pub sections: Vec<Section>,
}

/// A part of a longer list.
#[derive(Clone, Debug, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: usize,
    /// Where to go on, `None` at the end.
    pub next: Option<usize>,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Self { items: Vec::new(), total: 0, next: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    pub uri: String,
    pub name: String,
    pub description: String,
    pub owner: String,
    pub owner_username: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub tracks: Page<Track>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlbumType {
    #[default]
    Album,
    Single,
    Ep,
    Compilation,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Album {
    pub uri: String,
    pub name: String,
    pub artists: Vec<ArtistRef>,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub year: Option<u32>,
    /// ISO 8601, empty when unknown.
    pub date: String,
    pub kind: AlbumType,
    pub label: String,
    pub copyright: Vec<String>,
    pub tracks: Page<Track>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub kind: AlbumType,
    pub year: Option<u32>,
    pub card: Card,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct City {
    pub name: String,
    pub country: String,
    pub listeners: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Artist {
    pub uri: String,
    pub name: String,
    pub verified: bool,
    pub biography: String,
    pub links: Vec<Link>,
    pub avatar: ImageSet,
    pub header: ImageSet,
    pub gallery: Vec<ImageSet>,
    pub color: Option<u32>,
    pub monthly_listeners: u64,
    pub followers: u64,
    pub cities: Vec<City>,
    pub popular: Vec<Track>,
    pub releases: Vec<Release>,
    pub featuring: Vec<Card>,
    /// Where the full list of releases goes on, `None` when all are here.
    pub more_releases: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Credit {
    pub group: String,
    pub name: String,
    pub role: String,
    pub uri: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Credits {
    pub people: Vec<Credit>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LibraryItem {
    pub card: Card,
    pub pinned: bool,
    pub added_at: String,
    pub played_at: String,
    /// Songs in Liked Songs, playlists in a folder.
    pub count: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Day {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub card: Card,
    pub day: Option<Day>,
}

/// A podcast or an audiobook.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    pub uri: String,
    pub name: String,
    /// The publisher or the authors.
    pub by: String,
    pub description: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub is_book: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Episode {
    pub track: Track,
    pub description: String,
    /// ISO 8601, empty when unknown.
    pub date: String,
    pub video: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchKind {
    Tracks,
    Albums,
    Artists,
    Playlists,
    Users,
    Podcasts,
    Audiobooks,
    Episodes,
    Authors,
}

impl SearchKind {
    pub const ALL: [Self; 9] = [
        Self::Tracks,
        Self::Artists,
        Self::Albums,
        Self::Playlists,
        Self::Podcasts,
        Self::Episodes,
        Self::Audiobooks,
        Self::Users,
        Self::Authors,
    ];
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub best: Vec<Card>,
    /// Only kinds that found something.
    pub groups: Vec<(SearchKind, Page<Card>)>,
    /// How it was spelled for Spotify, to go on with.
    pub term: String,
    /// Artists that only the other spelling found. They stand first.
    pub added: usize,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.best.is_empty() && self.groups.is_empty()
    }

    pub fn group(&self, kind: SearchKind) -> &[Card] {
        self.groups.iter().find(|g| g.0 == kind).map_or(&[], |g| &g.1.items)
    }

    /// One list of everything: Spotify's best matches in its order, then some of every kind in
    /// turn, first those that have the words in their name.
    pub fn mixed(&self, most: usize) -> Vec<Card> {
        const TURN: [(SearchKind, usize); 5] =
            [(SearchKind::Artists, 1), (SearchKind::Tracks, 2), (SearchKind::Playlists, 2), (SearchKind::Albums, 1), (SearchKind::Podcasts, 1)];
        let wanted = crate::spelling::Wanted::new(&self.term);
        let mut rest = TURN.map(|(kind, count)| {
            let (fit, other): (Vec<_>, Vec<_>) = self.group(kind).iter().partition(|c| wanted.is_in(&c.title) || wanted.is_in(&c.subtitle));
            (fit.into_iter().chain(other), count)
        });
        let mut out: Vec<Card> = Vec::new();
        let mut add = |card: &Card| {
            let new = out.len() < most && out.iter().all(|c| c.uri != card.uri);
            if new {
                out.push(card.clone());
            }
            new
        };
        self.best.iter().for_each(|c| {
            add(c);
        });
        loop {
            let mut more = false;
            for (cards, count) in &mut rest {
                more |= cards.filter(|c| add(c)).take(*count).count() > 0;
            }
            if !more {
                return out;
            }
        }
    }
}

impl Default for SearchKind {
    fn default() -> Self {
        Self::Tracks
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub name: String,
    pub avatar: ImageSet,
}

/// The page of a person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub uri: String,
    pub name: String,
    pub avatar: ImageSet,
    pub followers: u64,
    pub following: u64,
    /// The listener follows this person.
    pub followed: bool,
    pub own: bool,
    pub can_follow: bool,
    pub bio: String,
    pub artists: Vec<Card>,
    pub playlists: Vec<Card>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Unknown,
    Free,
    Premium,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Canvas {
    pub url: String,
    pub is_video: bool,
}

/// Turns a link of the Spotify site, or an address, into an address: `spotify:album:…`.
pub fn uri_from_link(text: &str) -> Option<String> {
    let text = text.trim();
    let valid = |kind: &str, id: &str| {
        let known = matches!(kind, "track" | "album" | "artist" | "playlist" | "show" | "episode" | "user" | "genre" | "audiobook" | "chapter");
        let id_fits = !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.%".contains(&b));
        (known && id_fits).then(|| format!("spotify:{kind}:{id}"))
    };
    if let Some(rest) = text.strip_prefix("spotify:") {
        if text == LIKED_SONGS {
            return Some(text.into());
        }
        let (kind, id) = rest.split_once(':')?;
        return valid(kind, id);
    }
    let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")).unwrap_or(text);
    let path = rest.strip_prefix("open.spotify.com/")?;
    let path = path.split(['?', '#']).next()?;
    let mut parts = path.split('/').filter(|p| !p.is_empty() && !p.starts_with("intl-")).peekable();
    if parts.peek() == Some(&"embed") {
        parts.next();
    }
    let kind = parts.next()?;
    if kind == "collection" {
        return Some(LIKED_SONGS.into());
    }
    valid(kind, parts.next()?)
}

/// The address of the page on the Spotify site, for "Copy link".
pub fn link_from_uri(uri: &str) -> Option<String> {
    if Kind::of_uri(uri) == Kind::LikedSongs {
        return Some("https://open.spotify.com/collection/tracks".into());
    }
    let (kind, id) = uri.strip_prefix("spotify:")?.split_once(':')?;
    (!id.contains(':')).then(|| format!("https://open.spotify.com/{kind}/{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_addresses_turn_into_each_other() {
        for text in [
            "https://open.spotify.com/album/1a2B?si=xyz",
            "http://open.spotify.com/intl-de/album/1a2B",
            "open.spotify.com/embed/album/1a2B#x",
            "  spotify:album:1a2B ",
        ] {
            assert_eq!(uri_from_link(text).as_deref(), Some("spotify:album:1a2B"), "{text}");
        }
        assert_eq!(uri_from_link("https://open.spotify.com/collection/tracks").as_deref(), Some(LIKED_SONGS));
        for bad in ["", "hello", "https://example.com/album/1", "spotify:album:", "spotify:album:a/b", "https://open.spotify.com/album"] {
            assert_eq!(uri_from_link(bad), None, "{bad}");
        }
        assert_eq!(link_from_uri("spotify:track:abc").as_deref(), Some("https://open.spotify.com/track/abc"));
        assert_eq!(link_from_uri("local:file"), None);
    }

    #[test]
    fn addresses_tell_the_kind() {
        for (uri, kind) in [
            ("spotify:track:1", Kind::Track),
            ("spotify:user:me:folder:00ff", Kind::Folder),
            ("spotify:user:me:playlist:1", Kind::Playlist),
            ("spotify:user:me", Kind::User),
            ("spotify:user:me:collection", Kind::LikedSongs),
            (LIKED_SONGS_PLAYLIST, Kind::LikedSongs),
            (YOUR_EPISODES_PLAYLIST, Kind::YourEpisodes),
            ("nonsense", Kind::Other),
        ] {
            assert_eq!(Kind::of_uri(uri), kind, "{uri}");
        }
    }

    #[test]
    fn the_file_that_fits_the_size_is_taken() {
        let set = liked_songs_cover();
        assert!(set.for_side(64).unwrap().ends_with("300.png"));
        assert!(set.for_side(301).unwrap().ends_with("640.png"));
        assert!(set.for_side(2000).unwrap().ends_with("640.png"));
        assert_eq!(ImageSet::default().for_side(10), None);
    }
}
