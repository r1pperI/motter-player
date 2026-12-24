//! Spotify's DJ: songs with spoken lines between them. The lines come as text, and Spotify makes
//! the sound of each when it is asked.

use crate::api::Api;
use crate::catalog::{Narration, Track};
use crate::error::Error;
use crate::proto;
use serde_json::Value;

pub const PLAYLIST: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";
const SESSION: &str = "/lexicon-session-provider/context-resolve/v2/session";

/// What comes next, in order: lines have a narration, songs only their address.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub entries: Vec<Track>,
    /// Where the next part is.
    pub next: Option<String>,
}

impl Api {
    /// The beginning, or the part at `next`.
    pub async fn dj(&self, next: Option<&str>) -> Result<Part, Error> {
        let first = format!("{SESSION}?contextUri={PLAYLIST}&reason=interactive");
        let mut part = read(&self.dj_page(next.unwrap_or(&first)).await?);
        // The beginning may only say where the songs are.
        if part.entries.iter().all(|t| t.narration.is_some()) {
            if let Some(next) = part.next.take() {
                let more = read(&self.dj_page(&next).await?);
                part.entries.extend(more.entries);
                part.next = more.next;
            }
        }
        Ok(part)
    }

    /// The MP3 of a line.
    pub async fn dj_voice(&self, line: &Narration) -> Result<Vec<u8>, Error> {
        self.dj_sound(voice_request(line)).await
    }
}

/// Only addresses of the DJ itself are followed.
fn path_of(address: &str) -> Option<String> {
    let path = format!("/{}", address.strip_prefix("hm://")?);
    let rest = path.strip_prefix(SESSION)?;
    let inside = rest.starts_with('/') && !rest.contains("..") && !rest.contains('\\') && !rest.to_ascii_lowercase().contains("%2e");
    inside.then_some(path)
}

fn read(answer: &Value) -> Part {
    let mut out = Part::default();
    out.entries.extend(line(&answer["metadata"], "welcome"));
    let pages: Vec<&Value> = match answer["pages"].as_array() {
        Some(pages) => pages.iter().collect(),
        None => vec![answer],
    };
    for page in pages {
        for track in page["tracks"].as_array().into_iter().flatten() {
            let Some(uri) = track["uri"].as_str().filter(|u| u.starts_with("spotify:track:")) else { continue };
            out.entries.extend(line(&track["metadata"], "intro"));
            out.entries.push(Track { uri: uri.to_owned(), ..Default::default() });
            out.entries.extend(line(&track["metadata"], "outro"));
        }
        out.next = page["next_page_url"].as_str().and_then(path_of);
    }
    out
}

fn line(metadata: &Value, which: &str) -> Option<Track> {
    let get = |name: &str| metadata[format!("narration.{which}.{name}")].as_str().unwrap_or_default().to_owned();
    let narration = Narration { ssml: get("ssml"), provider: get("tts_provider"), voice: get("voice") };
    (!narration.ssml.is_empty()).then(|| {
        let number = narration.ssml.bytes().fold(5381u64, |a, b| a.wrapping_mul(33) ^ u64::from(b));
        Track {
            uri: format!("dj:{which}:{number:016x}"),
            title: "DJ".into(),
            artist_names: "Spotify".into(),
            playable: true,
            narration: Some(narration),
            ..Default::default()
        }
    })
}

fn voice_request(line: &Narration) -> Vec<u8> {
    let provider = match line.provider.to_ascii_uppercase().as_str() {
        "CLOUD_TTS" => 1,
        "READSPEAKER" => 2,
        "POLLY" => 3,
        "WELL_SAID" => 4,
        "SONANTIC_DEPRECATED" => 5,
        "OPENAI" => 7,
        "SONANTIC_LARGE" => 8,
        "ELEVEN_LABS" => 9,
        other => other.parse().ok().filter(|n| (1..=9).contains(n)).unwrap_or(6),
    };
    let mut out = [proto::text(2, &line.ssml), proto::number(3, 5)].concat();
    if let Ok(voice) = line.voice.parse() {
        out.extend(proto::number(5, voice));
    }
    out.extend(proto::number(6, provider));
    out.extend(proto::number(7, 44100));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Message;
    use serde_json::json;

    #[test]
    fn lines_stand_between_the_songs() {
        let next = "hm://lexicon-session-provider/context-resolve/v2/session/abc?page=2";
        let answer = json!({
            "metadata": { "narration.welcome.ssml": "<speak>Hi</speak>", "narration.welcome.voice": "12" },
            "pages": [{ "next_page_url": next, "tracks": [
                { "uri": "spotify:track:a", "metadata": { "narration.intro.ssml": "<speak>One</speak>", "narration.intro.tts_provider": "polly" } },
                { "uri": "spotify:delimiter" },
                { "uri": "spotify:track:b", "metadata": {} } ] }] });
        let part = read(&answer);
        let kinds: Vec<&str> = part.entries.iter().map(|t| t.uri.rsplit_once(':').unwrap().0).collect();
        assert_eq!(kinds, ["dj:welcome", "dj:intro", "spotify:track", "spotify:track"]);
        assert_eq!(part.next.as_deref(), Some("/lexicon-session-provider/context-resolve/v2/session/abc?page=2"));
        // Later pages come without the frame.
        assert_eq!(read(&answer["pages"][0]).entries.len(), 3);
        assert_eq!(read(&Value::Null), Part::default());
    }

    #[test]
    fn other_addresses_are_not_followed() {
        for bad in [
            "https://example.com/x",
            "hm://other/path",
            "hm://lexicon-session-provider/context-resolve/v2/session/../../x",
            "hm://lexicon-session-provider/context-resolve/v2/session/%2E%2e/x",
            "hm://lexicon-session-provider/context-resolve/v2/sessions",
        ] {
            assert_eq!(path_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_line_is_ordered_as_mp3() {
        let bytes = voice_request(&Narration { ssml: "<speak/>".into(), provider: "eleven_labs".into(), voice: "7".into() });
        let m = Message::read(&bytes).unwrap();
        assert_eq!((m.text(2), m.number(3), m.number(5), m.number(6), m.number(7)), ("<speak/>", 5, 7, 9, 44100));
        let bytes = voice_request(&Narration::default());
        assert_eq!(Message::read(&bytes).unwrap().number(6), 6);
    }
}
