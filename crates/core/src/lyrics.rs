//! Lyrics from Spotify, from LRCLIB and from files, and which of them is the most exact.

use crate::api::{encode, Api};
use crate::brand;
use crate::catalog::Track;
use crate::parse::number;
use serde_json::Value;
use std::time::Duration;

const MOST_BYTES: usize = 128 << 10;
const MOST_LINES: usize = 2048;
const MOST_TIMES: usize = 16;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    pub start_ms: u64,
    pub end_ms: u64,
    /// With the space behind it.
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// 0 for lyrics without times.
    pub start_ms: u64,
    pub text: String,
    /// Empty when only the line has a time.
    pub words: Vec<Word>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Timing {
    #[default]
    None,
    Lines,
    Words,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub timing: Timing,
    /// Shown under the text.
    pub provider: String,
    pub right_to_left: bool,
}

impl Lyrics {
    fn new(lines: Vec<Line>, timed: bool, provider: &str) -> Option<Self> {
        let sung = lines.iter().filter(|l| !l.text.trim().is_empty()).count();
        let by_word = lines.iter().filter(|l| !l.words.is_empty()).count();
        let timing = match timed {
            true if by_word * 2 > sung => Timing::Words,
            true => Timing::Lines,
            false => Timing::None,
        };
        (sung > 0).then(|| Self { lines, timing, provider: provider.into(), right_to_left: false })
    }

    /// The line that is sung at this time.
    pub fn line_at(&self, ms: u64) -> Option<usize> {
        if self.timing == Timing::None {
            return None;
        }
        self.lines.partition_point(|l| l.start_ms <= ms).checked_sub(1)
    }
}

/// Spotify's answer.
pub fn from_spotify(answer: &Value) -> Option<Lyrics> {
    let v = &answer["lyrics"];
    let timed = matches!(v["syncType"].as_str(), Some("LINE_SYNCED" | "SYLLABLE_SYNCED"));
    let time = |v: &Value| number(v).unwrap_or(0);
    let lines = v["lines"].as_array()?.iter().take(MOST_LINES).map(|l| {
        let text = l["words"].as_str().unwrap_or_default();
        let mut rest = text.chars();
        let words = l["syllables"].as_array().into_iter().flatten().map(|s| Word {
            start_ms: time(&s["startTimeMs"]),
            end_ms: time(&s["endTimeMs"]),
            text: rest.by_ref().take(time(&s["numChars"]) as usize).collect(),
        });
        let words: Vec<Word> = words.filter(|w| !w.text.is_empty()).collect();
        // Syllables that don't cover the line would hide a part of it.
        let whole = words.iter().map(|w| w.text.len()).sum::<usize>() == text.len();
        Line { start_ms: time(&l["startTimeMs"]), text: text.trim().into(), words: if whole { words } else { Vec::new() } }
    });
    let mut lyrics = Lyrics::new(lines.collect(), timed, v["providerDisplayName"].as_str().unwrap_or("Spotify"))?;
    lyrics.right_to_left = v["isRtlLanguage"] == true;
    Some(lyrics)
}

/// `mm:ss.xx`, also with more minutes and without the part behind the point.
fn time_tag(tag: &str) -> Option<u64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, part) = rest.split_once(['.', ':']).unwrap_or((rest, ""));
    let digits = |t: &str| (!t.is_empty() && t.len() <= 4 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<u64>().ok()).flatten();
    let part = if part.is_empty() { 0 } else { digits(part).filter(|_| part.len() <= 3)? * [100, 10, 1][part.len() - 1] };
    Some(digits(minutes)? * 60_000 + digits(seconds).filter(|s| *s < 60)? * 1000 + part)
}

/// The LRC format, or plain text when nothing in it has a time.
pub fn from_lrc(text: &str, provider: &str) -> Option<Lyrics> {
    if text.len() > MOST_BYTES {
        return None;
    }
    let (mut timed, mut plain) = (Vec::new(), Vec::new());
    for raw in text.lines().take(MOST_LINES) {
        let (mut rest, mut times) = (raw.trim(), Vec::new());
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            match time_tag(tag.trim()) {
                Some(ms) if times.len() < MOST_TIMES => times.push(ms),
                Some(_) => {}
                // "[Chorus]" is text, "[ar:Name]" is not.
                None if tag.contains(':') => {}
                None => break,
            }
            rest = after.trim_start();
        }
        if times.is_empty() {
            if !raw.trim().starts_with('[') || !rest.is_empty() {
                plain.push(Line { text: rest.trim().into(), ..Default::default() });
            }
        } else {
            timed.extend(times.into_iter().map(|start_ms| Line { start_ms, text: rest.trim().into(), words: Vec::new() }));
        }
    }
    if timed.is_empty() {
        return Lyrics::new(plain, false, provider);
    }
    timed.sort_by_key(|l| l.start_ms);
    Lyrics::new(timed, true, provider)
}

/// LRCLIB's own format with a time for every word: a small part of YAML.
fn from_lyricsfile(text: &str, provider: &str) -> Option<Lyrics> {
    if text.len() > MOST_BYTES {
        return None;
    }
    let mut lines: Vec<Line> = Vec::new();
    let (mut inside, mut line_indent, mut in_words) = (false, None, false);
    for raw in text.lines() {
        let content = raw.trim_start();
        let indent = raw.len() - content.len();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if indent == 0 && !content.starts_with('-') {
            inside = content.trim_end() == "lines:";
            continue;
        }
        if !inside {
            continue;
        }
        let (item, field) = match content.strip_prefix("- ") {
            Some(field) => (true, field.trim_start()),
            None => (false, content),
        };
        if item {
            let outer = *line_indent.get_or_insert(indent);
            if indent <= outer {
                if lines.len() == MOST_LINES {
                    break;
                }
                lines.push(Line::default());
                in_words = false;
            } else if in_words {
                lines.last_mut()?.words.push(Word::default());
            }
        }
        let line = lines.last_mut()?;
        let Some((name, value)) = field.split_once(':') else { continue };
        let value = value.trim();
        match (name.trim(), in_words) {
            ("words", _) => in_words = true,
            ("text", false) => line.text = unquote(value),
            ("start_ms", false) => line.start_ms = value.parse().ok()?,
            ("text", true) => line.words.last_mut()?.text = unquote(value),
            ("start_ms", true) => line.words.last_mut()?.start_ms = value.parse().ok()?,
            ("end_ms", true) => line.words.last_mut()?.end_ms = value.parse().ok()?,
            _ => {}
        }
    }
    for line in &mut lines {
        let joined: String = line.words.iter().map(|w| w.text.as_str()).collect();
        if joined.trim() != line.text.trim() {
            // Words without their spaces.
            let spaced = line.words.iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
            if spaced == line.text.trim() {
                let last = line.words.len().saturating_sub(1);
                line.words.iter_mut().enumerate().for_each(|(i, w)| w.text = format!("{}{}", w.text.trim(), if i < last { " " } else { "" }));
            } else {
                line.words.clear();
            }
        }
    }
    lines.sort_by_key(|l| l.start_ms);
    Lyrics::new(lines, true, provider)
}

fn unquote(value: &str) -> String {
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return serde_json::from_str(value).unwrap_or_else(|_| inner.to_owned());
    }
    match value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        Some(inner) => inner.replace("''", "'"),
        None => value.to_owned(),
    }
}

pub fn from_lrclib(answer: &Value) -> Option<Lyrics> {
    const NAME: &str = "LRCLIB";
    if answer["instrumental"] == true {
        return None;
    }
    let text = |name: &str| answer[name].as_str().filter(|t| !t.trim().is_empty());
    let by_word = if answer["hasWordSync"] == true { text("lyricsfile").and_then(|t| from_lyricsfile(t, NAME)) } else { None };
    by_word.or_else(|| from_lrc(text("syncedLyrics")?, NAME)).or_else(|| from_lrc(text("plainLyrics")?, NAME))
}

/// The more exact one. The first wins a tie.
fn better(first: Option<Lyrics>, second: Option<Lyrics>) -> Option<Lyrics> {
    match (first, second) {
        (Some(a), Some(b)) if b.timing > a.timing => Some(b),
        (None, b) => b,
        (a, _) => a,
    }
}

async fn ask_lrclib(track: &Track) -> Option<Lyrics> {
    let artist = track.artists.first().map_or(track.artist_names.as_str(), |a| a.name.as_str());
    let seconds = (track.duration_ms + 500) / 1000;
    if track.title.is_empty() || artist.is_empty() || seconds == 0 {
        return None;
    }
    let album = track.album.as_ref().map_or("", |a| a.name.as_str());
    let url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}&album_name={}&duration={seconds}",
        encode(&track.title), encode(artist), encode(album)
    );
    let request = crate::api::client().get(url).header("User-Agent", format!("{}/{}", brand::FILE_NAME, brand::VERSION));
    let answer = request.send().await.ok()?.error_for_status().ok()?;
    from_lrclib(&answer.json().await.ok()?)
}

/// Asks both at once. `api` is `None` for files of the listener and without an account.
pub async fn find(api: Option<&Api>, track: &Track) -> Option<Lyrics> {
    let spotify = async {
        let answer = api?.lyrics(&track.uri).await.ok()??;
        from_spotify(&answer)
    };
    let mut other = std::pin::pin!(ask_lrclib(track));
    let mut spotify = std::pin::pin!(spotify);
    let (mut early, mut ended) = (None, false);
    let own = tokio::select! {
        own = &mut spotify => own,
        answer = &mut other => {
            (early, ended) = (answer, true);
            (&mut spotify).await
        }
    };
    if !ended && own.as_ref().is_none_or(|l| l.timing < Timing::Words) {
        let patience = Duration::from_millis(if own.is_some() { 1500 } else { 5000 });
        early = tokio::time::timeout(patience, other).await.ok().flatten();
    }
    better(own, early)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_in_lrc() {
        for (tag, ms) in [("01:02.34", Some(62_340)), ("1:02", Some(62_000)), ("00:00.5", Some(500)), ("100:00.123", Some(6_000_123)), ("0:61", None), ("ar:Name", None), ("", None), ("1:-2", None), ("1:2.1234", None)] {
            assert_eq!(time_tag(tag), ms, "{tag}");
        }
    }

    #[test]
    fn lrc_with_everything_in_it() {
        let l = from_lrc("[ar:Vera Lund]\n[00:10.00][00:30.00]Again\n[00:20.00] Once\n[00:25.00]\n", "file").unwrap();
        let lines: Vec<_> = l.lines.iter().map(|l| (l.start_ms, l.text.as_str())).collect();
        assert_eq!(lines, [(10_000, "Again"), (20_000, "Once"), (25_000, ""), (30_000, "Again")]);
        assert_eq!((l.timing, l.line_at(9_999), l.line_at(10_000), l.line_at(99_000)), (Timing::Lines, None, Some(0), Some(3)));
        let p = from_lrc("[Chorus]\nLa la\n\nLa", "file").unwrap();
        assert_eq!((p.timing, p.lines.len(), p.lines[0].text.as_str(), p.line_at(5)), (Timing::None, 4, "[Chorus]", None));
        assert!(from_lrc("", "x").is_none() && from_lrc("[ar:x]", "x").is_none());
        assert!(from_lrc(&"a\n".repeat(MOST_BYTES), "x").is_none());
        assert_eq!(from_lrc(&"[00:01.00]".repeat(50), "x"), None);
        assert_eq!(from_lrc(&format!("{}La", "[00:01.00]".repeat(50)), "x").unwrap().lines.len(), MOST_TIMES);
    }

    #[test]
    fn spotify_with_numbers_or_text_as_times() {
        let l = from_spotify(&json!({ "lyrics": { "syncType": "SYLLABLE_SYNCED", "providerDisplayName": "Someone", "isRtlLanguage": false, "lines": [
            { "startTimeMs": "1000", "words": "Їде поїзд", "syllables": [{ "startTimeMs": 1000, "endTimeMs": "1500", "numChars": 4 }, { "startTimeMs": 1500, "endTimeMs": 2000, "numChars": "5" }] },
            { "startTimeMs": 3000, "words": "♪", "syllables": [] }, { "startTimeMs": 4000, "words": "a b", "syllables": [{ "startTimeMs": 1, "endTimeMs": 2, "numChars": 1 }] }] } })).unwrap();
        assert_eq!((l.lines[0].words[0].text.as_str(), l.lines[0].words[1].text.as_str(), l.lines[0].start_ms), ("Їде ", "поїзд", 1000));
        assert_eq!((l.timing, l.lines[2].words.len(), l.provider.as_str()), (Timing::Lines, 0, "Someone"), "one line of three has words");
        assert_eq!(from_spotify(&json!({ "lyrics": { "syncType": "UNSYNCED", "lines": [{ "words": "x" }] } })).unwrap().timing, Timing::None);
        assert!(from_spotify(&json!({})).is_none() && from_spotify(&json!({ "lyrics": { "lines": [] } })).is_none());
    }

    #[test]
    fn lrclib_with_and_without_words() {
        let file = "version: 1\nlines:\n  - text: \"One two\"\n    start_ms: 100\n    end_ms: 900\n    words:\n      - text: One\n        start_ms: 100\n        end_ms: 400\n      - text: 'two'\n        start_ms: 400\n        end_ms: 900\nother: 1\n";
        let l = from_lrclib(&json!({ "hasWordSync": true, "lyricsfile": file, "syncedLyrics": "[00:00.10]One two" })).unwrap();
        assert_eq!((l.timing, l.lines.len(), l.lines[0].words[0].text.as_str(), l.lines[0].words[1].end_ms), (Timing::Words, 1, "One ", 900));
        assert_eq!(from_lrclib(&json!({ "hasWordSync": true, "lyricsfile": "?", "syncedLyrics": "[00:00.10]One" })).unwrap().timing, Timing::Lines);
        assert_eq!(from_lrclib(&json!({ "syncedLyrics": null, "plainLyrics": "One" })).unwrap().timing, Timing::None);
        assert!(from_lrclib(&json!({ "instrumental": true, "plainLyrics": "x" })).is_none());
    }

    #[test]
    fn the_more_exact_lyrics_win_and_the_first_wins_a_tie() {
        let l = |timing, provider: &str| Some(Lyrics { timing, provider: provider.into(), ..Default::default() });
        let name = |l: Option<Lyrics>| l.unwrap().provider;
        assert_eq!(name(better(l(Timing::Lines, "a"), l(Timing::Lines, "b"))), "a");
        assert_eq!(name(better(l(Timing::None, "a"), l(Timing::Lines, "b"))), "b");
        assert_eq!((name(better(None, l(Timing::None, "b"))), better(None, None)), ("b".into(), None));
    }
}
