//! Reads Spotify's answers. They are not promised to stay as they are, so a missing field is never
//! an error here: what has no address or name is left out, everything else is shown as far as known.

use crate::catalog::*;
use crate::proto::Message;
use serde_json::Value;

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// Numbers come as numbers or as text.
pub(crate) fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_f64().filter(|n| *n >= 0.).map(|n| n as u64)).or_else(|| value.as_str()?.trim().parse().ok())
}

fn first<'a>(values: impl IntoIterator<Item = &'a Value>) -> &'a Value {
    values.into_iter().find(|v| !v.is_null()).unwrap_or(&Value::Null)
}

fn first_text<'a>(values: impl IntoIterator<Item = &'a Value>) -> String {
    values.into_iter().filter_map(Value::as_str).find(|t| !t.is_empty()).unwrap_or_default().to_owned()
}

/// The object inside its wrappers, and its address, which sometimes only a wrapper has.
#[derive(Clone, Copy)]
pub struct Entity<'a> {
    pub value: &'a Value,
    outer_uri: &'a str,
}

impl<'a> Entity<'a> {
    pub fn of(mut value: &'a Value) -> Self {
        const REAL: [&str; 18] = [
            "Track", "Episode", "Chapter", "Album", "PreRelease", "Artist", "Playlist", "PseudoPlaylist", "Folder", "User", "Podcast",
            "Show", "Audiobook", "Genre", "Author", "AuthorV2", "NotFound", "Entity",
        ];
        let mut outer_uri = "";
        for _ in 0..8 {
            if let Some(uri) = value["_uri"].as_str().or(value["uri"].as_str()).filter(|u| !u.is_empty()) {
                outer_uri = uri;
            }
            let known = value["__typename"].as_str().is_some_and(|t| REAL.contains(&t));
            if known || ["name", "profile", "identityTrait"].iter().any(|k| !value[*k].is_null()) {
                break;
            }
            match ["data", "item", "itemV2", "content", "track", "entity"].iter().map(|k| &value[*k]).find(|v| v.is_object()) {
                Some(inner) => value = inner,
                None => break,
            }
        }
        Self { value, outer_uri }
    }

    pub fn typename(&self) -> &'a str {
        self.value["__typename"].as_str().unwrap_or_default()
    }

    pub fn uri(&self) -> String {
        let own = first_text([&self.value["uri"], &self.value["_uri"]]);
        if own.is_empty() { self.outer_uri.to_owned() } else { own }
    }
}

/// The first list of picture files in `value`, however deep it is.
pub fn images(value: &Value) -> ImageSet {
    fn find(value: &Value, depth: u32) -> Option<&Vec<Value>> {
        if depth == 0 {
            return None;
        }
        match value {
            Value::Object(map) => {
                let here = map.get("sources").and_then(Value::as_array).filter(|s| !s.is_empty());
                here.or_else(|| map.values().find_map(|v| find(v, depth - 1)))
            }
            Value::Array(items) => items.iter().find_map(|v| find(v, depth - 1)),
            _ => None,
        }
    }
    let side = |source: &Value, names: [&str; 2]| names.iter().find_map(|n| number(&source[*n])).filter(|n| *n > 0).map(|n| n as u32);
    let sources = find(value, 8).into_iter().flatten().filter_map(|s| {
        let url = s["url"].as_str().filter(|u| u.starts_with("https://"))?;
        Some(ImageSource { url: url.into(), width: side(s, ["width", "maxWidth"]), height: side(s, ["height", "maxHeight"]) })
    });
    ImageSet { sources: sources.collect() }
}

fn hex(text: &str) -> Option<u32> {
    let digits = text.trim_start_matches('#');
    (digits.len() == 6).then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

/// The first color in `value`, as `0xRRGGBB`.
pub fn color(value: &Value) -> Option<u32> {
    fn find(value: &Value, depth: u32) -> Option<u32> {
        if depth == 0 {
            return None;
        }
        let map = match value {
            Value::Object(map) => map,
            Value::Array(items) => return items.iter().find_map(|v| find(v, depth - 1)),
            _ => return None,
        };
        for key in ["colorDark", "colorRaw", "colorLight"] {
            if let Some(found) = map.get(key).and_then(|c| c["hex"].as_str()).and_then(hex) {
                return Some(found);
            }
        }
        for key in ["backgroundTintedBase", "backgroundBase"] {
            if let Some(c) = map.get(key) {
                if let (Some(r), Some(g), Some(b)) = (number(&c["red"]), number(&c["green"]), number(&c["blue"])) {
                    return Some(((r.min(255) << 16) | (g.min(255) << 8) | b.min(255)) as u32);
                }
            }
        }
        map.values().find_map(|v| find(v, depth - 1))
    }
    find(value, 7)
}

/// Descriptions are HTML: the text of it, with links as plain words.
pub fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(['<', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with('<') {
            let tag = rest[1..].trim_start_matches('/').to_ascii_lowercase();
            // "a < b" is no tag.
            let is_tag = tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '!');
            match rest.find('>').filter(|_| is_tag) {
                Some(end) => {
                    let name: String = tag.chars().take_while(char::is_ascii_alphanumeric).collect();
                    if matches!(name.as_str(), "br" | "p" | "li" | "div") && !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    rest = &rest[end + 1..];
                }
                None => {
                    out.push('<');
                    rest = &rest[1..];
                }
            }
            continue;
        }
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let decoded = end.and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let code = name.strip_prefix('#')?;
                    let code = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

fn artist_refs(value: &Value) -> Vec<ArtistRef> {
    list(&value["items"])
        .iter()
        .map(|a| {
            let e = Entity::of(a);
            ArtistRef { uri: e.uri(), name: first_text([&e.value["profile"]["name"], &e.value["name"]]) }
        })
        .filter(|a| !a.name.is_empty())
        .collect()
}

fn joined(artists: &[ArtistRef]) -> String {
    artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

fn duration(value: &Value) -> u64 {
    [&value["duration"], &value["trackDuration"]].into_iter().find_map(|d| number(&d["totalMilliseconds"])).unwrap_or(0)
}

fn is_explicit(value: &Value) -> bool {
    value["contentRating"]["label"] == "EXPLICIT"
}

pub fn is_video(value: &Value) -> bool {
    value["trackMediaType"] == "VIDEO" || value["mediaType"] == "VIDEO"
}

/// A song, or an episode or chapter as it is listed among songs.
pub fn track(value: &Value) -> Option<Track> {
    let e = Entity::of(value);
    let v = e.value;
    let uri = e.uri();
    if e.typename() == "NotFound" || uri.is_empty() {
        return None;
    }
    if matches!(Kind::of_uri(&uri), Kind::Episode) {
        return episode(value).map(|e| e.track);
    }
    let title = string(&v["name"]);
    if title.is_empty() {
        return None;
    }
    let mut artists = artist_refs(&v["artists"]);
    if artists.is_empty() {
        artists = artist_refs(&v["firstArtist"]);
        artists.extend(artist_refs(&v["otherArtists"]));
    }
    let album = &v["albumOfTrack"];
    Some(Track {
        uri,
        title,
        artist_names: joined(&artists),
        artists,
        album: album["uri"].as_str().map(|uri| AlbumRef { uri: uri.into(), name: string(&album["name"]) }),
        duration_ms: duration(v),
        art: images(first([&album["coverArt"], &v["visualIdentity"]])),
        playable: v["playability"]["playable"] != false,
        explicit: is_explicit(v),
        plays: number(&v["playcount"]),
        number: number(&v["trackNumber"]).unwrap_or(0) as u32,
        disc: number(&v["discNumber"]).unwrap_or(1) as u32,
        ..Default::default()
    })
}

fn show_of(value: &Value) -> Entity<'_> {
    Entity::of(first([&value["podcastV2"], &value["audiobookV2"], &value["podcast"], &value["audiobook"]]))
}

fn people_behind(value: &Value) -> String {
    let authors = list(&value["authorsV2"]).iter().chain(list(&value["authors"]));
    let authors: Vec<String> = authors.map(|a| string(&Entity::of(a).value["name"])).filter(|n| !n.is_empty()).collect();
    if authors.is_empty() { first_text([&value["publisher"]["name"], &value["publisherName"]]) } else { authors.join(", ") }
}

pub fn episode(value: &Value) -> Option<Episode> {
    let e = Entity::of(value);
    let (v, uri) = (e.value, e.uri());
    let title = string(&v["name"]);
    if uri.is_empty() || title.is_empty() {
        return None;
    }
    let show = show_of(v);
    let show_name = string(&show.value["name"]);
    let own = images(&v["coverArt"]);
    Some(Episode {
        track: Track {
            uri,
            title,
            artist_names: show_name.clone(),
            album: Some(AlbumRef { uri: show.uri(), name: show_name }).filter(|a| !a.uri.is_empty()),
            duration_ms: duration(v),
            art: if own.is_empty() { images(&show.value["coverArt"]) } else { own },
            playable: v["playability"]["playable"] != false,
            explicit: is_explicit(v),
            ..Default::default()
        },
        description: plain(&first_text([&v["description"], &v["htmlDescription"]])),
        date: string(&v["releaseDate"]["isoString"]),
        video: list(&v["mediaTypes"]).iter().any(|t| t == "VIDEO"),
    })
}

/// Anything with a cover and a name. `None` for kinds this program doesn't know.
pub fn card(value: &Value) -> Option<Card> {
    let e = Entity::of(value);
    let (v, uri) = (e.value, e.uri());
    if uri.is_empty() || e.typename() == "NotFound" {
        return None;
    }
    let kind = Kind::of_uri(&uri);
    if kind == Kind::LikedSongs {
        let title = string(&v["name"]);
        return Some(Card { kind, uri: LIKED_SONGS.into(), title, art: liked_songs_cover(), ..Default::default() });
    }
    if !v["identityTrait"].is_null() {
        return trait_card(v, uri);
    }
    let mut card = Card { kind, uri, color: color(v), ..Default::default() };
    match kind {
        Kind::Track | Kind::Episode => {
            let t = track(value)?;
            (card.title, card.subtitle, card.art) = (t.title.clone(), t.artist_names.clone(), t.art.clone());
            card.track = Some(Box::new(t));
        }
        Kind::Album => {
            card.title = string(&v["name"]);
            card.subtitle = joined(&artist_refs(&v["artists"]));
            card.art = images(first([&v["coverArt"], &v["visualIdentity"]]));
        }
        Kind::Artist => {
            card.title = first_text([&v["profile"]["name"], &v["name"]]);
            card.art = images(first([&v["visuals"]["avatarImage"], &v["visualIdentity"]]));
        }
        Kind::Playlist | Kind::YourEpisodes => {
            card.title = string(&v["name"]);
            let description = plain(v["description"].as_str().unwrap_or_default());
            let owner = Entity::of(&v["ownerV2"]).value;
            card.subtitle = if description.is_empty() { string(&owner["name"]) } else { description };
            card.art = playlist_images(v);
        }
        Kind::Folder => card.title = string(&v["name"]),
        Kind::Show | Kind::Audiobook => {
            card.title = string(&v["name"]);
            card.subtitle = people_behind(v);
            card.art = images(first([&v["coverArt"], &v["visualIdentity"]]));
        }
        Kind::User => {
            card.title = first_text([&v["displayName"], &v["name"], &v["username"]]);
            card.art = images(&v["avatar"]);
        }
        Kind::Genre | Kind::Author => {
            card.title = string(&v["name"]);
            card.art = images(first([&v["image"], &v["visualIdentity"], &v["avatar"]]));
        }
        Kind::LikedSongs | Kind::Other => return None,
    }
    (!card.title.is_empty()).then_some(card)
}

/// What a search found. A playlist shows whose it is, not what is written about it.
fn found(value: &Value) -> Option<Card> {
    let mut card = card(value)?;
    let owner = Entity::of(&Entity::of(value).value["ownerV2"]).value["name"].as_str().unwrap_or_default();
    if card.kind == Kind::Playlist && !owner.is_empty() {
        card.subtitle = owner.to_owned();
    }
    Some(card)
}

fn playlist_images(v: &Value) -> ImageSet {
    let set = images(first([&v["images"], &v["image"]]));
    if !set.is_empty() {
        return set;
    }
    let url = attribute(v, "image_url");
    if url.starts_with("https://") { ImageSet::one(url) } else { set }
}

fn attribute<'a>(v: &'a Value, key: &str) -> &'a str {
    list(&v["attributes"]).iter().find(|a| a["key"] == key).and_then(|a| a["value"].as_str()).unwrap_or_default()
}

/// The newer, uniform shape of home and recents.
fn trait_card(v: &Value, uri: String) -> Option<Card> {
    let kind = match v["entityTypeTrait"]["type"].as_str().unwrap_or_default() {
        "ENTITY_TYPE_TRACK" => Kind::Track,
        "ENTITY_TYPE_ALBUM" => Kind::Album,
        "ENTITY_TYPE_ARTIST" => Kind::Artist,
        "ENTITY_TYPE_PLAYLIST" => Kind::Playlist,
        "ENTITY_TYPE_PODCAST" => Kind::Show,
        "ENTITY_TYPE_AUDIOBOOK" => Kind::Audiobook,
        "ENTITY_TYPE_EPISODE" => Kind::Episode,
        _ => Kind::of_uri(&uri),
    };
    let identity = &v["identityTrait"];
    let title = string(&identity["name"]);
    if title.is_empty() || kind == Kind::Other {
        return None;
    }
    let names: Vec<String> = list(&identity["contributors"]["items"]).iter().map(|c| string(&c["name"])).filter(|n| !n.is_empty()).collect();
    let subtitle = names.join(", ");
    let art = images(&v["visualIdentityTrait"]);
    let track = matches!(kind, Kind::Track | Kind::Episode).then(|| {
        Box::new(Track {
            uri: uri.clone(),
            title: title.clone(),
            artist_names: subtitle.clone(),
            art: art.clone(),
            playable: true,
            ..Default::default()
        })
    });
    Some(Card { kind, uri, title, subtitle, art, color: color(&v["visualIdentityTrait"]), track })
}

/// Where the list goes on after `got` items from `offset`.
fn next_offset(value: &Value, offset: usize, got: usize, total: usize) -> Option<usize> {
    if let Some(info) = value.get("pagingInfo").filter(|i| i.is_object()) {
        return number(&info["nextOffset"]).map(|n| n as usize).filter(|n| *n > offset);
    }
    let end = offset + got;
    (got > 0 && end < total).then_some(end)
}

fn page<T>(value: &Value, items: &Value, offset: usize, read: impl Fn(&Value) -> Option<T>) -> Page<T> {
    let raw = list(items);
    let total = number(&value["totalCount"]).map_or(offset + raw.len(), |n| n as usize);
    Page { items: raw.iter().filter_map(read).collect(), total, next: next_offset(value, offset, raw.len(), total) }
}

pub fn home(data: &Value) -> Home {
    let home = &data["home"];
    let chips = list(&home["homeChips"]).iter().filter_map(|c| {
        let label = first_text([&c["label"]["transformedLabel"], &c["label"]["translatedBaseText"], &c["label"]]);
        let id = string(&c["id"]);
        (!id.is_empty() && !label.is_empty()).then_some(Chip { id, label })
    });
    let sections = list(&home["sectionContainer"]["sections"]["items"]).iter().filter_map(section);
    let greeting = first_text([&home["greeting"]["transformedLabel"], &home["greeting"]["translatedBaseText"]]);
    Home { greeting, chips: chips.collect(), sections: sections.collect() }
}

fn label(value: &Value) -> String {
    first_text([&value["transformedLabel"], &value["translatedBaseText"], &value["text"], value])
}

fn section(value: &Value) -> Option<Section> {
    let mut cards: Vec<Card> = Vec::new();
    for item in list(&value["sectionItems"]["items"]) {
        let content = &item["content"];
        if content["__typename"] == "ListResponseWrapper" {
            cards.extend(list(&content["data"]["items"]["items"]).iter().filter_map(card));
        } else {
            cards.extend(card(item));
        }
    }
    let mut seen = std::collections::HashSet::new();
    cards.retain(|c| seen.insert(c.uri.clone()));
    let data = &value["data"];
    let section = Section { uri: string(&value["uri"]), title: label(&data["title"]), subtitle: label(&data["subtitle"]), cards };
    (!section.cards.is_empty()).then_some(section)
}

pub fn browse(data: &Value) -> Vec<Section> {
    let tile = |item: &Value| {
        let data = &item["content"]["data"];
        let look = first([&data["data"]["cardRepresentation"], &data["cardRepresentation"]]);
        let (uri, title) = (string(&item["uri"]), label(&look["title"]));
        let color = look["backgroundColor"]["hex"].as_str().and_then(hex);
        (!uri.is_empty() && !title.is_empty()).then(|| Card { kind: Kind::Genre, uri, title, art: images(&look["artwork"]), color, ..Default::default() })
    };
    let sections = list(&data["browseStart"]["sections"]["items"]).iter().map(|s| Section {
        uri: string(&s["uri"]),
        title: label(&s["data"]["title"]),
        subtitle: String::new(),
        cards: list(&s["sectionItems"]["items"]).iter().filter_map(tile).collect(),
    });
    sections.filter(|s| !s.cards.is_empty()).collect()
}

fn search_key(kind: SearchKind) -> &'static str {
    match kind {
        SearchKind::Tracks => "tracksV2",
        SearchKind::Albums => "albumsV2",
        SearchKind::Artists => "artists",
        SearchKind::Playlists => "playlists",
        SearchKind::Users => "users",
        SearchKind::Podcasts => "podcasts",
        SearchKind::Audiobooks => "audiobooks",
        SearchKind::Episodes => "episodes",
        SearchKind::Authors => "authors",
    }
}

/// One group of a search. Without `pagingInfo` the overview holds only a taste of it, and the group
/// has to be asked for from the start.
pub fn search_page(data: &Value, kind: SearchKind, offset: usize) -> Page<Card> {
    let group = &data["searchV2"][search_key(kind)];
    page(group, &group["items"], offset, |v| if is_video(Entity::of(v).value) { None } else { found(v) })
}

pub fn search(data: &Value) -> SearchResults {
    let best = list(&data["searchV2"]["topResultsV2"]["itemsV2"]).iter().filter(|v| !is_video(Entity::of(v).value)).filter_map(found).collect();
    let groups = SearchKind::ALL.into_iter().filter_map(|kind| {
        let mut found = search_page(data, kind, 0);
        if data["searchV2"][search_key(kind)]["pagingInfo"].is_null() && found.total > found.items.len() {
            found.next = Some(0);
        }
        (!found.items.is_empty()).then_some((kind, found))
    });
    SearchResults { best, groups: groups.collect(), ..Default::default() }
}

pub fn recent_searches(data: &Value) -> Vec<Card> {
    list(&data["recentSearches"]["recentSearchesItems"]["items"]).iter().filter_map(found).collect()
}

fn year(date: &Value) -> Option<u32> {
    number(&date["year"]).map(|y| y as u32).or_else(|| date["isoString"].as_str()?.get(..4)?.parse().ok())
}

fn album_type(value: &Value) -> AlbumType {
    match value["type"].as_str().or(value["albumType"].as_str()).unwrap_or_default().to_ascii_uppercase().as_str() {
        "SINGLE" => AlbumType::Single,
        "EP" => AlbumType::Ep,
        "COMPILATION" => AlbumType::Compilation,
        _ => AlbumType::Album,
    }
}

/// `None` when there is no album, or nothing of it that could be shown.
pub fn album(data: &Value, offset: usize) -> Option<Album> {
    let v = &data["albumUnion"];
    let name = string(&v["name"]);
    if name.is_empty() {
        return None;
    }
    let (uri, art, artists) = (first_text([&v["uri"], &v["_uri"]]), images(&v["coverArt"]), artist_refs(&v["artists"]));
    let raw = first([&v["tracksV2"], &v["tracks"]]);
    let mut tracks = page(raw, &raw["items"], offset, |item| track(&item["track"]));
    for t in &mut tracks.items {
        t.art = art.clone();
        t.album = Some(AlbumRef { uri: uri.clone(), name: name.clone() });
    }
    Some(Album {
        year: year(&v["date"]),
        date: string(&v["date"]["isoString"]),
        kind: album_type(v),
        label: string(&v["label"]),
        copyright: list(&v["copyright"]["items"]).iter().map(|c| string(&c["text"])).filter(|t| !t.is_empty()).collect(),
        color: color(first([&v["coverArt"], &v["visualIdentity"]])),
        uri,
        name,
        artists,
        art,
        tracks,
    })
}

fn playlist_entry(item: &Value) -> Option<Track> {
    let mut t = track(&item["itemV2"])?;
    t.uid = string(&item["uid"]);
    t.added_at = string(&item["addedAt"]["isoString"]);
    Some(t)
}

/// `username` is the signed-in listener.
pub fn playlist(data: &Value, offset: usize, username: &str) -> Option<Playlist> {
    let v = &data["playlistV2"];
    if v["__typename"] != "Playlist" {
        return None;
    }
    let owner = Entity::of(&v["ownerV2"]).value;
    let owner_username = string(&owner["username"]);
    let is_mine = !username.is_empty() && owner_username == username;
    Some(Playlist {
        uri: first_text([&v["uri"], &v["_uri"]]),
        name: string(&v["name"]),
        description: plain(v["description"].as_str().unwrap_or_default()),
        owner: if is_mine { String::new() } else { string(&owner["name"]) },
        owner_username,
        art: playlist_images(v),
        color: hex(attribute(v, "primary_color")).or_else(|| color(&v["images"])),
        tracks: page(&v["content"], &v["content"]["items"], offset, playlist_entry),
    })
}

pub fn liked_songs(data: &Value, offset: usize) -> Option<Page<Track>> {
    let v = &data["me"]["library"]["tracks"];
    v["items"].as_array()?;
    Some(page(v, &v["items"], offset, |item| {
        let mut t = track(&item["track"])?;
        t.added_at = string(&item["addedAt"]["isoString"]);
        Some(t)
    }))
}

pub fn single_track(data: &Value) -> Option<Track> {
    track(&data["trackUnion"])
}

fn release(value: &Value) -> Option<Release> {
    let mut card = card(value)?;
    let v = Entity::of(value).value;
    let (kind, year) = (album_type(v), year(&v["date"]));
    card.subtitle = year.map(|y| y.to_string()).unwrap_or_default();
    (card.kind == Kind::Album).then_some(Release { kind, year, card })
}

/// Lists hold releases, or groups of editions of one release: then the first stands for it.
fn releases(value: &Value) -> impl Iterator<Item = Release> + '_ {
    list(&value["items"]).iter().filter_map(|item| match item["releases"]["items"].as_array() {
        Some(editions) => editions.iter().find_map(release),
        None => release(item),
    })
}

pub fn discography(data: &Value, offset: usize) -> Page<Release> {
    let all = &data["artistUnion"]["discography"]["all"];
    let raw = list(&all["items"]).len();
    let total = number(&all["totalCount"]).unwrap_or(0) as usize;
    Page { items: releases(all).collect(), total, next: next_offset(all, offset, raw, total) }
}

pub fn artist(data: &Value) -> Option<Artist> {
    let v = &data["artistUnion"];
    let (profile, stats, disco) = (&v["profile"], &v["stats"], &v["discography"]);
    let name = string(&profile["name"]);
    if name.is_empty() {
        return None;
    }
    let verification = &v["onPlatformReputationTrait"]["verification"];
    let mut seen = std::collections::HashSet::new();
    let lists = ["popularReleasesAlbums", "albums", "singles", "compilations"];
    let found = lists.iter().flat_map(|l| releases(&disco[*l])).filter(|r| seen.insert(r.card.uri.clone())).collect();
    let header = images(&v["headerImage"]);
    Some(Artist {
        more_releases: None,
        uri: first_text([&v["uri"], &v["_uri"]]),
        name,
        verified: profile["verified"] == true || verification["isVerified"] == true || verification["isRegistered"] == true,
        biography: plain(profile["biography"]["text"].as_str().unwrap_or_default()),
        links: list(&profile["externalLinks"]["items"])
            .iter()
            .map(|l| Link { name: string(&l["name"]), url: string(&l["url"]) })
            .filter(|l| l.url.starts_with("https://") || l.url.starts_with("http://"))
            .collect(),
        avatar: images(&v["visuals"]["avatarImage"]),
        gallery: list(&v["visuals"]["gallery"]["items"]).iter().map(images).filter(|i| !i.is_empty()).collect(),
        header: if header.is_empty() { images(&v["visuals"]["headerImage"]) } else { header },
        color: color(&v["visuals"]),
        monthly_listeners: number(&stats["monthlyListeners"]).unwrap_or(0),
        followers: number(&stats["followers"]).unwrap_or(0),
        cities: list(&stats["topCities"]["items"])
            .iter()
            .map(|c| City { name: string(&c["city"]), country: string(&c["country"]), listeners: number(&c["numberOfListeners"]).unwrap_or(0) })
            .collect(),
        popular: list(&disco["topTracks"]["items"]).iter().filter_map(|t| track(&t["track"])).collect(),
        releases: found,
        featuring: list(&v["relatedContent"]["featuringV2"]["items"]).iter().filter_map(card).collect(),
    })
}

pub fn credits(data: &Value) -> Credits {
    let v = &data["trackUnion"]["creditsTrait"];
    let person = |c: &Value| Credit { group: string(&c["roleGroup"]["name"]), name: string(&c["name"]), role: string(&c["role"]), uri: string(&c["uri"]) };
    Credits {
        people: list(&v["contributors"]["items"]).iter().map(person).filter(|p| !p.name.is_empty()).collect(),
        sources: list(&v["sources"]["items"]).iter().map(|s| string(&s["name"])).filter(|n| !n.is_empty()).collect(),
    }
}

pub fn library(data: &Value, offset: usize) -> Option<Page<LibraryItem>> {
    let v = &data["me"]["libraryV3"];
    v["items"].as_array()?;
    Some(page(v, &v["items"], offset, |item| {
        let e = Entity::of(&item["item"]);
        let mut card = card(&item["item"])?;
        if e.typename() == "PseudoPlaylist" && card.art.is_empty() {
            card.art = images(&e.value["image"]);
        }
        Some(LibraryItem {
            pinned: item["pinned"] == true,
            added_at: string(&item["addedAt"]["isoString"]),
            played_at: string(&item["playedAt"]["isoString"]),
            count: number(&e.value["count"]).or_else(|| number(&e.value["playlistCount"])),
            card,
        })
    }))
}

pub fn recents(data: &Value, offset: usize) -> Page<Recent> {
    let v = &data["lists"][0]["items"];
    page(v, &v["items"], offset, |item| {
        let at = first([&item["addedAt"], &item["data"]["addedAt"], &item["entity"]["addedAt"]]);
        let part = |name: &str| number(&at[name]).map(|n| n as u32);
        let day = part("year").zip(part("month")).zip(part("day")).map(|((year, month), day)| Day { year, month, day });
        Some(Recent { card: card(item)?, day })
    })
}

pub fn show(data: &Value) -> Option<Show> {
    let v = &data["podcastUnionV2"];
    let name = string(&v["name"]);
    (!name.is_empty()).then(|| Show {
        uri: first_text([&v["uri"], &v["_uri"]]),
        by: people_behind(v),
        description: plain(&first_text([&v["description"], &v["htmlDescription"]])),
        art: images(&v["coverArt"]),
        color: color(&v["coverArt"]),
        is_book: v["__typename"] == "Audiobook",
        name,
    })
}

pub fn episodes(data: &Value, offset: usize) -> Page<Episode> {
    let v = &data["podcastUnionV2"];
    let v = first([&v["episodesV2"], &v["chaptersV2"]]);
    page(v, &v["items"], offset, |item| episode(&item["entity"]))
}

pub fn single_episode(data: &Value) -> Option<Episode> {
    episode(&data["episodeUnionV2"])
}

/// The page of a person, which comes as Protocol Buffers.
pub fn profile(bytes: &[u8]) -> Option<Profile> {
    let m = Message::read(bytes)?;
    if m.text(2).is_empty() && m.text(1).is_empty() {
        return None;
    }
    let art = |url: &str| if url.starts_with("https://") { ImageSet::one(url) } else { ImageSet::default() };
    let cards = |field: u32, kind: Kind| -> Vec<Card> {
        let all = m.messages(field).filter(|p| !p.text(1).is_empty());
        all.map(|p| Card { kind, uri: p.text(1).into(), title: p.text(2).into(), subtitle: p.text(5).into(), art: art(p.text(3)), ..Default::default() }).collect()
    };
    Some(Profile {
        uri: m.text(1).into(),
        name: m.text(2).into(),
        avatar: art(m.text(3)),
        followers: m.number(4),
        following: m.number(5),
        followed: m.is(6),
        own: m.is(10),
        can_follow: m.is(23),
        bio: m.text(27).into(),
        artists: cards(7, Kind::Artist),
        playlists: cards(8, Kind::Playlist),
    })
}

pub fn plan(data: &Value) -> Plan {
    match data["me"]["account"]["product"].as_str().map(str::to_ascii_lowercase).as_deref() {
        Some("premium") => Plan::Premium,
        Some("free" | "open") => Plan::Free,
        _ => Plan::Unknown,
    }
}

pub fn account(data: &Value) -> Option<Account> {
    let v = &data["me"]["profile"];
    let username = first_text([&v["username"], &v["accountId"]]);
    (!username.is_empty()).then(|| Account { name: first_text([&v["name"], &v["username"]]), avatar: images(&v["avatar"]), username })
}

/// In the order the addresses were asked in. Unknown ones count as not saved.
pub fn saved(data: &Value) -> Vec<bool> {
    list(&data["lookup"]).iter().map(|l| l["data"]["saved"] == true).collect()
}

pub fn canvas(data: &Value) -> Option<Canvas> {
    let v = &data["trackUnion"]["canvas"];
    let url = v["url"].as_str().filter(|u| u.starts_with("https://"))?;
    Some(Canvas { url: url.into(), is_video: v["type"].as_str().is_some_and(|t| t.starts_with("VIDEO")) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(id: &str, name: &str) -> Value {
        json!({ "__typename": "Track", "uri": format!("spotify:track:{id}"), "name": name,
            "artists": { "items": [
                { "uri": "spotify:artist:1", "profile": { "name": "Vera Lund" } },
                { "uri": "spotify:artist:2", "profile": { "name": "Ода" } } ] },
            "albumOfTrack": { "uri": "spotify:album:9", "name": "Last Crossing", "coverArt": { "sources": [
                { "url": "https://i.scdn.co/image/small", "width": 64, "height": 64 },
                { "url": "https://i.scdn.co/image/big", "width": 640, "height": 640 } ] } },
            "duration": { "totalMilliseconds": 237000 }, "playability": { "playable": true },
            "contentRating": { "label": "EXPLICIT" }, "trackNumber": 3, "discNumber": 1, "playcount": "28406227" })
    }

    #[test]
    fn a_profile_is_read() {
        use crate::proto::{bytes, number, text};
        let list = [text(1, "spotify:playlist:p"), text(2, "Rain"), text(3, "https://i.scdn.co/image/1"), text(5, "Mira")].concat();
        let all = [text(1, "spotify:user:mira"), text(2, "Mira"), text(3, "file:x"), number(4, 12), number(6, 1), bytes(8, &list), number(23, 1)].concat();
        let p = profile(&all).unwrap();
        assert_eq!((p.name.as_str(), p.followers, p.followed, p.can_follow, p.own), ("Mira", 12, true, true, false));
        assert!(p.avatar.is_empty() && p.artists.is_empty());
        assert_eq!((p.playlists[0].title.as_str(), p.playlists[0].kind), ("Rain", Kind::Playlist));
        assert_eq!(profile(&[]), None);
        assert_eq!(profile(b"<html>"), None);
    }
    #[test]
    fn a_song_is_read_from_every_wrapper() {
        let bare = song("a", "Cabin 412");
        for value in [bare.clone(), json!({ "data": bare }), json!({ "item": { "data": bare } }), json!({ "content": { "__typename": "TrackResponseWrapper", "data": bare } })] {
            let t = track(&value).unwrap();
            assert_eq!((t.uri.as_str(), t.title.as_str(), t.artist_names.as_str()), ("spotify:track:a", "Cabin 412", "Vera Lund, Ода"));
            assert_eq!((t.duration_ms, t.plays, t.number, t.explicit, t.playable), (237000, Some(28406227), 3, true, true));
            assert_eq!(t.album.unwrap().name, "Last Crossing");
            assert_eq!(t.art.for_side(100), Some("https://i.scdn.co/image/big"));
        }
    }

    #[test]
    fn a_song_in_the_other_shape() {
        let t = track(&json!({ "_uri": "spotify:track:b", "data": { "__typename": "Track", "name": "Loop A",
            "firstArtist": { "items": [{ "uri": "x", "profile": { "name": "One" } }] },
            "otherArtists": { "items": [{ "uri": "y", "profile": { "name": "Two" } }] },
            "trackDuration": { "totalMilliseconds": "1000" }, "playability": { "playable": false }, "playcount": 5 } })).unwrap();
        assert_eq!((t.uri.as_str(), t.artist_names.as_str(), t.duration_ms, t.playable, t.plays), ("spotify:track:b", "One, Two", 1000, false, Some(5)));
        assert!(track(&json!({ "__typename": "NotFound", "uri": "spotify:track:c", "name": "x" })).is_none());
        assert!(track(&json!({ "uri": "spotify:track:c" })).is_none() && track(&Value::Null).is_none());
    }

    #[test]
    fn a_playlist_with_its_entries() {
        let data = json!({ "playlistV2": { "__typename": "Playlist", "uri": "spotify:playlist:p", "name": "Дорога домой",
            "description": "Rock &amp; <a href=\"spotify:x\">Roll</a>",
            "ownerV2": { "data": { "name": "Mira", "username": "mira" } },
            "images": { "items": [{ "sources": [{ "url": "https://image-cdn-ak.spotifycdn.com/image/x", "width": null, "height": null }],
                "extractedColors": { "colorRaw": { "hex": "#102030" } } }] },
            "content": { "totalCount": 3, "items": [
                { "uid": "u1", "addedAt": { "isoString": "2026-01-02T03:04:05Z" }, "itemV2": { "data": song("a", "One") } },
                { "uid": "u2", "itemV2": { "data": { "__typename": "NotFound" } } } ] } } });
        let p = playlist(&data, 0, "someone").unwrap();
        assert_eq!((p.name.as_str(), p.description.as_str(), p.owner.as_str(), p.color), ("Дорога домой", "Rock & Roll", "Mira", Some(0x102030)));
        assert_eq!((p.tracks.items.len(), p.tracks.total, p.tracks.next), (1, 3, Some(2)), "what is missing still counts for the offset");
        assert_eq!((p.tracks.items[0].uid.as_str(), p.tracks.items[0].added_at.as_str()), ("u1", "2026-01-02T03:04:05Z"));
        assert_eq!(playlist(&data, 0, "mira").unwrap().owner, "");
        assert_eq!(playlist(&data, 1, "").unwrap().tracks.next, None);
        assert!(playlist(&json!({ "playlistV2": { "__typename": "NotFound" } }), 0, "").is_none());
    }

    #[test]
    fn an_album_gives_its_songs_the_cover() {
        let data = json!({ "albumUnion": { "uri": "spotify:album:9", "name": "Last Crossing", "type": "EP", "label": "Ferry",
            "artists": { "items": [{ "uri": "spotify:artist:1", "profile": { "name": "Vera Lund" } }] },
            "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/c", "width": 300, "height": 300 }] },
            "date": { "isoString": "2024-05-06T00:00:00Z" }, "copyright": { "items": [{ "type": "C", "text": "2024 Ferry" }] },
            "tracksV2": { "totalCount": 1, "items": [{ "uid": "x", "track": { "uri": "spotify:track:a", "name": "Song", "playcount": "7" } }] } } });
        let a = album(&data, 0).unwrap();
        assert_eq!((a.kind, a.year, a.label.as_str(), a.copyright.len()), (AlbumType::Ep, Some(2024), "Ferry", 1));
        let t = &a.tracks.items[0];
        assert_eq!((t.art.largest(), t.album.as_ref().unwrap().uri.as_str(), t.playable), (Some("https://i.scdn.co/image/c"), "spotify:album:9", true));
        assert!(album(&json!({ "albumUnion": { "__typename": "NotFound" } }), 0).is_none());
    }

    #[test]
    fn home_with_all_its_kinds_of_cards() {
        let data = json!({ "home": { "greeting": { "transformedLabel": "Good evening" },
            "homeChips": [{ "id": "music-chip", "label": { "transformedLabel": "Music" } }, { "id": "", "label": "x" }],
            "sectionContainer": { "sections": { "items": [
                { "uri": "spotify:section:1", "data": { "title": { "transformedLabel": "For you" } }, "sectionItems": { "items": [
                    { "uri": "spotify:playlist:p", "content": { "__typename": "PlaylistResponseWrapper", "data": { "__typename": "Playlist", "uri": "spotify:playlist:p", "name": "Daily Mix 1", "description": "Vera Lund and more", "images": { "items": [] } } } },
                    { "uri": "spotify:user:@:collection", "content": { "__typename": "UnknownType" } },
                    { "uri": "spotify:album:e", "content": { "__typename": "EntityResponseWrapper", "data": { "__typename": "Entity", "uri": "spotify:album:e",
                        "identityTrait": { "name": "Ochre", "contributors": { "items": [{ "name": "Teo Marsh" }] } }, "entityTypeTrait": { "type": "ENTITY_TYPE_ALBUM" },
                        "visualIdentityTrait": { "squareCoverImage": { "image": { "data": { "sources": [{ "url": "https://i.scdn.co/image/o", "maxWidth": 640, "maxHeight": 640 }] } } } } } } } ] } },
                { "data": { "title": { "transformedLabel": "Mixed" } }, "sectionItems": { "items": [
                    { "content": { "__typename": "ListResponseWrapper", "data": { "items": { "items": [{ "data": song("a", "One") }, { "data": song("a", "One") }] } } } } ] } },
                { "data": { "title": { "transformedLabel": "Empty" } }, "sectionItems": { "items": [] } } ] } } } });
        let h = home(&data);
        assert_eq!((h.greeting.as_str(), h.chips.len(), h.sections.len()), ("Good evening", 1, 2));
        let kinds: Vec<Kind> = h.sections[0].cards.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [Kind::Playlist, Kind::LikedSongs, Kind::Album]);
        assert_eq!((h.sections[0].cards[2].subtitle.as_str(), h.sections[0].cards[2].art.sources[0].width), ("Teo Marsh", Some(640)));
        assert_eq!(h.sections[1].cards.len(), 1);
        assert!(h.sections[1].cards[0].track.is_some());
    }

    #[test]
    fn search_leaves_out_videos_and_knows_where_to_go_on() {
        let mut video = song("v", "Clip");
        video["trackMediaType"] = "VIDEO".into();
        let data = json!({ "searchV2": {
            "topResultsV2": { "itemsV2": [{ "item": { "data": { "__typename": "Artist", "uri": "spotify:artist:1", "profile": { "name": "Vera Lund" }, "visuals": { "avatarImage": null } } } }, { "item": { "data": video } }] },
            "tracksV2": { "totalCount": 90, "items": [{ "item": { "data": song("a", "One") } }, { "item": { "data": video } }] },
            "albumsV2": { "totalCount": 60, "pagingInfo": { "nextOffset": 30 }, "items": [{ "data": { "__typename": "Album", "uri": "spotify:album:9", "name": "X" } }] },
            "playlists": { "totalCount": 1, "items": [{ "data": { "__typename": "Playlist", "uri": "spotify:playlist:p", "name": "2017", "description": "All of it", "ownerV2": { "data": { "__typename": "User", "name": "Mira" } } } }] },
            "users": { "totalCount": 0, "items": [] } } });
        let s = search(&data);
        assert_eq!((s.best.len(), s.best[0].title.as_str(), s.groups.len()), (1, "Vera Lund", 3));
        assert_eq!(s.group(SearchKind::Playlists)[0].subtitle, "Mira", "whose it is");
        assert_eq!(s.mixed(9).iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Vera Lund", "One", "2017", "X"]);
        assert_eq!(s.mixed(2).len(), 2);
        assert_eq!((s.groups[0].0, s.groups[0].1.items.len(), s.groups[0].1.next), (SearchKind::Tracks, 1, Some(0)));
        assert_eq!((s.groups[1].0, s.groups[1].1.next), (SearchKind::Albums, Some(30)));
        assert_eq!(search_page(&data, SearchKind::Tracks, 50).next, Some(52));
    }

    #[test]
    fn the_library_skips_what_is_gone() {
        let data = json!({ "me": { "libraryV3": { "totalCount": 4, "items": [
            { "pinned": true, "item": { "_uri": "spotify:collection:tracks", "data": { "__typename": "PseudoPlaylist", "name": "Liked Songs", "count": 214 } } },
            { "pinned": false, "addedAt": { "isoString": "2025-01-01T00:00:00Z" }, "item": { "_uri": "spotify:user:mira:folder:00ff", "data": { "__typename": "Folder", "name": "Поездки", "playlistCount": 2 } } },
            { "item": { "_uri": "spotify:playlist:x", "data": { "__typename": "NotFound" } } },
            { "item": { "_uri": "spotify:artist:1", "data": { "__typename": "Artist", "profile": { "name": "Ода" } } } } ] } } });
        let l = library(&data, 0).unwrap();
        assert_eq!(l.items.iter().map(|i| (i.card.kind, i.count)).collect::<Vec<_>>(), [(Kind::LikedSongs, Some(214)), (Kind::Folder, Some(2)), (Kind::Artist, None)]);
        assert!(l.items[0].pinned && l.next.is_none());
        assert!(library(&json!({}), 0).is_none());
    }

    #[test]
    fn an_artist_shows_every_release_once() {
        let r = |id: &str, kind: &str| json!({ "uri": format!("spotify:album:{id}"), "name": id, "type": kind, "date": { "year": 2020 } });
        let data = json!({ "artistUnion": { "uri": "spotify:artist:1", "profile": { "name": "Vera Lund", "biography": { "text": "One<br>two" },
                "externalLinks": { "items": [{ "name": "SITE", "url": "https://example.com" }, { "name": "BAD", "url": "file:///x" }] } },
            "stats": { "monthlyListeners": 1200, "followers": 34, "topCities": { "items": [{ "city": "Kyiv", "country": "UA", "numberOfListeners": 9 }] } },
            "onPlatformReputationTrait": { "verification": { "isVerified": true } },
            "discography": { "topTracks": { "items": [{ "track": song("a", "One") }] },
                "popularReleasesAlbums": { "items": [r("x", "ALBUM")] },
                "albums": { "items": [{ "releases": { "items": [r("x", "ALBUM"), r("x2", "ALBUM")] } }, { "releases": { "items": [r("y", "ALBUM")] } }] },
                "singles": { "items": [{ "releases": { "items": [r("z", "SINGLE")] } }] } } } });
        let a = artist(&data).unwrap();
        assert_eq!(a.releases.iter().map(|r| r.card.title.as_str()).collect::<Vec<_>>(), ["x", "y", "z"]);
        assert_eq!((a.verified, a.biography.as_str(), a.links.len(), a.cities[0].listeners, a.popular.len()), (true, "One\ntwo", 1, 9, 1));
        assert_eq!(a.releases[2].kind, AlbumType::Single);
    }

    #[test]
    fn podcasts_and_their_episodes() {
        let data = json!({ "podcastUnionV2": { "__typename": "Podcast", "uri": "spotify:show:s", "name": "Night Talk", "publisher": { "name": "Radio" },
            "episodesV2": { "totalCount": 9, "pagingInfo": { "nextOffset": null }, "items": [{ "entity": { "_uri": "spotify:episode:e", "data": { "__typename": "Episode", "name": "First",
                "description": "Hi", "duration": { "totalMilliseconds": 60000 }, "releaseDate": { "isoString": "2026-01-01T00:00:00Z" }, "mediaTypes": ["AUDIO", "VIDEO"],
                "podcastV2": { "data": { "uri": "spotify:show:s", "name": "Night Talk", "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/s" }] } } } } } }] } } });
        let s = show(&data).unwrap();
        assert_eq!((s.by.as_str(), s.is_book), ("Radio", false));
        let e = episodes(&data, 0);
        assert_eq!((e.items.len(), e.next), (1, None), "the answer says that this is the end");
        assert_eq!((e.items[0].track.artist_names.as_str(), e.items[0].video, e.items[0].track.art.is_empty()), ("Night Talk", true, false));
    }

    #[test]
    fn account_plan_recents_and_the_rest() {
        assert_eq!(plan(&json!({ "me": { "account": { "product": "premium" } } })), Plan::Premium);
        assert_eq!(plan(&json!({ "me": { "account": { "product": "free" } } })), Plan::Free);
        assert_eq!(plan(&json!({})), Plan::Unknown);
        assert_eq!(account(&json!({ "me": { "profile": { "username": "mira", "name": "Mira" } } })).unwrap().name, "Mira");
        assert_eq!(saved(&json!({ "lookup": [{ "data": { "saved": true } }, { "data": null }] })), [true, false]);
        assert!(canvas(&json!({ "trackUnion": { "canvas": null } })).is_none());
        let r = recents(&json!({ "lists": [{ "items": { "totalCount": 1, "items": [{ "addedAt": { "year": 2026, "month": 12, "day": 24 }, "entity": { "data": song("a", "One") } }] } }] }), 0);
        assert_eq!((r.items[0].day, r.items[0].card.title.as_str()), (Some(Day { year: 2026, month: 12, day: 24 }), "One"));
    }

    #[test]
    fn html_becomes_text() {
        for (html, text) in [("a &lt; b", "a < b"), ("5 < 6 & 7", "5 < 6 & 7"), ("&#39;x&#x27;", "'x'"), ("<p>One</p><p>Two</p>", "One\nTwo"), ("&unknown; ok", "&unknown; ok"), ("Привет &", "Привет &")] {
            assert_eq!(plain(html), text, "{html}");
        }
    }
}
