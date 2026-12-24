//! The listener's own music files: finding them, reading their tags and decoding them.

use motter_core::catalog::{AlbumRef, ArtistRef, ImageSet, Track};
use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTag};
use symphonia::core::units::{Time, TimeBase, Timestamp};

const SCHEME: &str = "local:";
/// In front of a path, the address of the cover inside that file.
pub const COVER_SCHEME: &str = "local-cover:";
const KINDS: [&str; 8] = ["mp3", "m4a", "aac", "flac", "ogg", "oga", "wav", "mp4"];
/// Folders inside folders, in case one contains itself.
const DEPTH: u32 = 16;

pub fn uri_of(path: &Path) -> String {
    format!("{SCHEME}{}", path.display())
}

pub fn path_of(uri: &str) -> Option<PathBuf> {
    uri.strip_prefix(SCHEME).map(PathBuf::from)
}

pub fn is_local_uri(uri: &str) -> bool {
    uri.starts_with(SCHEME)
}

pub fn is_music(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.iter().any(|k| k.eq_ignore_ascii_case(e)))
}

/// All music files in these folders and files, each once and in order.
pub fn find(places: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(place: &Path, depth: u32, found: &mut Vec<PathBuf>) {
        if place.is_file() {
            if is_music(place) {
                found.push(place.to_owned());
            }
        } else if depth > 0 {
            for entry in std::fs::read_dir(place).into_iter().flatten().flatten() {
                walk(&entry.path(), depth - 1, found);
            }
        }
    }
    let mut found = Vec::new();
    for place in places {
        walk(place, DEPTH, &mut found);
    }
    found.sort();
    found.dedup();
    found
}

type Format = Box<dyn FormatReader + 'static>;

fn open(source: Box<dyn MediaSource>, extension: Option<&str>) -> Result<Format, Error> {
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let stream = MediaSourceStream::new(source, Default::default());
    symphonia::default::get_probe().probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
}

fn open_file(path: &Path) -> Result<Format, Error> {
    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    open(Box::new(File::open(path)?), extension.as_deref())
}

/// All tags of the newest revision. Skips to it.
fn latest(format: &mut Format) -> Option<MetadataRevision> {
    let mut metadata = format.metadata();
    while !metadata.is_latest() {
        metadata.pop();
    }
    metadata.current().cloned()
}

/// What the tags say, with the name of the file for what they don't.
pub fn read(path: &Path) -> Option<Track> {
    let mut format = open_file(path).ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let duration_ms = track.time_base.zip(track.num_frames).and_then(|(base, frames)| millis(base, frames)).unwrap_or(0);
    let mut t = Track { uri: uri_of(path), duration_ms, playable: true, disc: 1, ..Default::default() };
    let (mut album, mut album_artist) = (String::new(), String::new());
    if let Some(revision) = latest(&mut format) {
        let tags = revision.media.tags.iter().chain(revision.per_track.iter().flat_map(|p| p.metadata.tags.iter()));
        for tag in tags.filter_map(|t| t.std.as_ref()) {
            match tag {
                StandardTag::TrackTitle(v) => t.title = v.trim().to_owned(),
                StandardTag::Artist(v) if !v.trim().is_empty() => t.artists.push(ArtistRef { uri: String::new(), name: v.trim().to_owned() }),
                StandardTag::AlbumArtist(v) => album_artist = v.trim().to_owned(),
                StandardTag::Album(v) => album = v.trim().to_owned(),
                StandardTag::TrackNumber(n) => t.number = *n as u32,
                StandardTag::DiscNumber(n) => t.disc = *n as u32,
                _ => {}
            }
        }
        if !revision.media.visuals.is_empty() {
            t.art = ImageSet::one(format!("{COVER_SCHEME}{}", path.display()));
        }
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if t.title.is_empty() {
        // "Artist - Title" is how many files are named.
        match stem.split_once(" - ").filter(|_| t.artists.is_empty()) {
            Some((artist, title)) => {
                t.artists.push(ArtistRef { uri: String::new(), name: artist.trim().to_owned() });
                t.title = title.trim().to_owned();
            }
            None => t.title = stem,
        }
    }
    if t.artists.is_empty() && !album_artist.is_empty() {
        t.artists.push(ArtistRef { uri: String::new(), name: album_artist });
    }
    t.artist_names = t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    if t.art.is_empty() {
        if let Some(cover) = cover_beside(path) {
            t.art = ImageSet::one(format!("{COVER_SCHEME}{}", cover.display()));
        }
    }
    t.album = (!album.is_empty()).then(|| AlbumRef { uri: String::new(), name: album });
    Some(t)
}

fn cover_beside(path: &Path) -> Option<PathBuf> {
    let names = ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg"];
    names.iter().map(|n| path.with_file_name(n)).find(|p| p.is_file())
}

/// The picture behind an address with [`COVER_SCHEME`]: in the tags of a song, or a file itself.
pub fn cover(uri: &str) -> Option<Vec<u8>> {
    let path = Path::new(uri.strip_prefix(COVER_SCHEME)?);
    if !is_music(path) {
        return std::fs::read(path).ok();
    }
    let revision = latest(&mut open_file(path).ok()?)?;
    revision.media.visuals.first().map(|v| v.data.to_vec())
}

/// The text of `.lrc` or `.txt` beside the song.
pub fn lyrics_beside(uri: &str) -> Option<String> {
    let path = path_of(uri)?;
    ["lrc", "txt"].iter().find_map(|e| {
        let file = path.with_extension(e);
        let fits = std::fs::metadata(&file).is_ok_and(|m| m.len() <= 128 << 10);
        fits.then(|| std::fs::read(file).ok()).flatten().map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned())
    })
}

fn millis(base: TimeBase, frames: u64) -> Option<u64> {
    Some(base.calc_time(Timestamp::new(i64::try_from(frames).ok()?))?.as_millis().max(0) as u64)
}

/// Turns a file, or an MP3 in memory, into stereo samples.
pub struct Decoder {
    format: Format,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: Option<TimeBase>,
    raw: Vec<f32>,
}

impl Decoder {
    pub fn file(path: &Path) -> Result<Self, String> {
        Self::new(open_file(path).map_err(|e| e.to_string())?)
    }

    pub fn mp3(bytes: Vec<u8>) -> Result<Self, String> {
        Self::new(open(Box::new(Cursor::new(bytes)), Some("mp3")).map_err(|e| e.to_string())?)
    }

    fn new(format: Format) -> Result<Self, String> {
        let track = format.default_track(TrackType::Audio).ok_or("no sound in it")?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no sound in it")?;
        let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| e.to_string())?;
        let (track, base) = (track.id, track.time_base);
        Ok(Self { format, decoder, track, base, raw: Vec::new() })
    }

    /// The next piece: its rate, where it starts, and its samples as left and right in turn in
    /// `out`. `None` at the end.
    pub fn next(&mut self, out: &mut Vec<f32>) -> Option<(u32, Option<u64>)> {
        loop {
            let packet = self.format.next_packet().ok().flatten()?;
            if packet.track_id != self.track {
                continue;
            }
            let at = self.base.and_then(|b| b.calc_time(packet.pts)).map(|t| t.as_millis().max(0) as u64);
            // A damaged piece is left out.
            let sound = match self.decoder.decode(&packet) {
                Ok(sound) => sound,
                Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                Err(_) => return None,
            };
            let (rate, channels) = (sound.spec().rate(), sound.spec().channels().count());
            if channels == 0 || sound.samples_interleaved() == 0 {
                continue;
            }
            sound.copy_to_vec_interleaved(&mut self.raw);
            to_stereo(&self.raw, channels, out);
            return Some((rate, at));
        }
    }

    pub fn seek(&mut self, ms: u64) -> bool {
        let to = SeekTo::Time { time: Time::from_millis(ms as i64), track_id: Some(self.track) };
        let done = self.format.seek(SeekMode::Accurate, to).is_ok();
        self.decoder.reset();
        done
    }
}

fn to_stereo(raw: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    match channels {
        1 => out.extend(raw.iter().flat_map(|s| [*s, *s])),
        2 => out.extend_from_slice(raw),
        _ => {
            // Front left and right as they are, the center and the others quieter on both sides.
            for frame in raw.chunks_exact(channels) {
                let others = frame[2..].iter().sum::<f32>() * 0.5 / (channels - 2) as f32;
                out.extend([(frame[0] * 0.7 + others).clamp(-1., 1.), (frame[1] * 0.7 + others).clamp(-1., 1.)]);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tone of 440 Hz as a mono WAV file.
    pub(crate) fn wav(rate: u32, ms: u64) -> Vec<u8> {
        let count = (u64::from(rate) * ms / 1000) as u32;
        let mut out = Vec::from(*b"RIFF");
        out.extend((36 + count * 2).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend(rate.to_le_bytes());
        out.extend((rate * 2).to_le_bytes());
        out.extend(b"\x02\0\x10\0data");
        out.extend((count * 2).to_le_bytes());
        for i in 0..count {
            let s = (i as f32 * 440. * std::f32::consts::TAU / rate as f32).sin();
            out.extend(((s * 8000.) as i16).to_le_bytes());
        }
        out
    }

    #[test]
    fn files_are_found_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("Альбом");
        std::fs::create_dir(&deep).unwrap();
        let song = deep.join("Vera Lund - Harbour Glass.WAV");
        std::fs::write(&song, wav(8000, 1500)).unwrap();
        std::fs::write(deep.join("cover.jpg"), b"picture").unwrap();
        std::fs::write(song.with_extension("lrc"), "\u{feff}[00:01.00]Hi").unwrap();
        std::fs::write(dir.path().join("note.txt"), "x").unwrap();
        let found = find(&[dir.path().to_owned(), song.clone()]);
        assert_eq!(found, std::slice::from_ref(&song));
        let t = read(&song).unwrap();
        assert_eq!((t.title.as_str(), t.artist_names.as_str(), t.duration_ms), ("Harbour Glass", "Vera Lund", 1500));
        assert_eq!(cover(t.art.largest().unwrap()).unwrap(), b"picture");
        assert_eq!(lyrics_beside(&t.uri).unwrap(), "[00:01.00]Hi");
        assert_eq!(path_of(&t.uri).unwrap(), song);
        assert!(is_local_uri(&t.uri) && !is_local_uri("spotify:track:a"));
        std::fs::write(&song, "damaged").unwrap();
        assert!(read(&song).is_none() && Decoder::file(&song).is_err());
    }

    #[test]
    fn decoding_and_seeking() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, wav(8000, 2000)).unwrap();
        let mut d = Decoder::file(&path).unwrap();
        let (mut piece, mut frames) = (Vec::new(), 0);
        while let Some((rate, _)) = d.next(&mut piece) {
            assert_eq!(rate, 8000);
            assert!(piece.chunks(2).all(|f| f[0] == f[1]));
            frames += piece.len() / 2;
        }
        assert_eq!(frames, 16_000);
        assert!(d.seek(1000));
        let (_, at) = d.next(&mut piece).unwrap();
        assert!(at.unwrap().abs_diff(1000) < 200, "{at:?}");
    }

    #[test]
    fn more_channels_become_two() {
        let mut out = vec![9.];
        to_stereo(&[1., 0., 1., 1.], 4, &mut out);
        assert_eq!(out, [1., 0.5]);
    }
}
