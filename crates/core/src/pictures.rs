//! Gets covers, keeps them on disk up to a limit, and knows the addresses of the largest files.

use crate::api::client;
use crate::user_data;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use std::{fs, io};

/// No cover is larger than this.
const MOST: usize = 24 << 20;

/// The address of the largest file of a picture, if one is known besides the listed ones.
pub fn largest(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    match host {
        "i.scdn.co" | "image-cdn-ak.spotifycdn.com" | "image-cdn-fa.spotifycdn.com" => {
            let id = path.strip_prefix("image/")?;
            if id.len() != 40 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let size = match &id[..12] {
                "ab67616d0000" => "82c1",
                "ab6761610000" => "e5eb",
                "ab67706c0000" => "bebb",
                "ab67706f0000" => "0004",
                _ => return None,
            };
            Some(format!("https://{host}/image/{}{size}{}", &id[..12], &id[16..])).filter(|u| u != url)
        }
        "seed-mix-image.spotifycdn.com" | "dailymix-images.scdn.co" => {
            let (before, last) = path.rsplit_once('/')?;
            matches!(last, "default" | "large").then(|| format!("https://{host}/{before}/xlarge"))
        }
        "pickasso.spotifycdn.com" => {
            let rest = path.strip_prefix("image/ab67c0de0000")?;
            let (size, name) = rest.split_once('/')?;
            (size.len() == 4 && size != "bada").then(|| format!("https://{host}/image/ab67c0de0000bada/{name}"))
        }
        _ => None,
    }
}

#[derive(Clone)]
pub struct Pictures {
    dir: PathBuf,
}

impl Default for Pictures {
    fn default() -> Self {
        Self { dir: user_data::data_dir().join("covers") }
    }
}

impl Pictures {
    fn path(&self, url: &str) -> PathBuf {
        let sum = ring::digest::digest(&ring::digest::SHA256, url.as_bytes());
        let name: String = sum.as_ref()[..16].iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join(&name[..2]).join(name)
    }

    /// From the disk, or from the network and then onto the disk.
    pub async fn get(&self, url: &str) -> Option<Vec<u8>> {
        let path = self.path(url);
        let file = path.clone();
        let stored = tokio::task::spawn_blocking(move || {
            let bytes = fs::read(&file).ok().filter(|b| !b.is_empty())?;
            // What is looked at often stays when the space gets short.
            let old = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if old.is_some_and(|age| age > Duration::from_secs(86_400)) {
                let _ = fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(SystemTime::now()));
            }
            Some(bytes)
        });
        if let Some(bytes) = stored.await.ok().flatten() {
            return Some(bytes);
        }
        let bytes = download(url).await?;
        let copy = bytes.clone();
        let _ = tokio::task::spawn_blocking(move || user_data::write_whole(&path, &copy)).await;
        Some(bytes)
    }

    /// The largest file there is, or else the listed one.
    pub async fn get_largest(&self, url: &str) -> Option<Vec<u8>> {
        if let Some(large) = largest(url) {
            if let Some(bytes) = self.get(&large).await {
                return Some(bytes);
            }
        }
        self.get(url).await
    }

    fn files(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        let folders = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let files = folders.flat_map(|d| fs::read_dir(d.path()).into_iter().flatten().flatten());
        files.filter_map(|f| f.metadata().ok().filter(|m| m.is_file()).map(|m| (f.path(), m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)))).collect()
    }

    pub fn size(&self) -> u64 {
        self.files().iter().map(|f| f.1).sum()
    }

    /// Removes what was not looked at for the longest time, until `most` bytes are left.
    pub fn trim(&self, most: u64) {
        let mut files = self.files();
        let mut size: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.2);
        for (path, bytes, _) in files {
            if size <= most {
                break;
            }
            if fs::remove_file(path).is_ok() {
                size -= bytes;
            }
        }
    }

    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// The silent film of a song. It is not stored.
pub async fn film(url: &str) -> Option<Vec<u8>> {
    download(url).await
}

async fn download(url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut answer = client().get(url).send().await.ok()?.error_for_status().ok()?;
    let mut bytes = Vec::new();
    while let Some(part) = answer.chunk().await.ok()? {
        bytes.extend_from_slice(&part);
        if bytes.len() > MOST {
            return None;
        }
    }
    (!bytes.is_empty()).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_the_largest_files() {
        let tail = "0123456789abcdef01234567";
        for (from, to) in [("ab67616d00001e02", "ab67616d000082c1"), ("ab6761610000f178", "ab6761610000e5eb"), ("ab67706c0000da84", "ab67706c0000bebb"), ("ab67706f00000002", "ab67706f00000004")] {
            assert_eq!(largest(&format!("https://i.scdn.co/image/{from}{tail}")), Some(format!("https://i.scdn.co/image/{to}{tail}")));
        }
        assert_eq!(largest("https://dailymix-images.scdn.co/v2/img/x/1/en/default").as_deref(), Some("https://dailymix-images.scdn.co/v2/img/x/1/en/xlarge"));
        assert_eq!(largest("https://pickasso.spotifycdn.com/image/ab67c0de0000deef/dt/v1").as_deref(), Some("https://pickasso.spotifycdn.com/image/ab67c0de0000bada/dt/v1"));
        for none in ["https://i.scdn.co/image/short", "https://example.com/image/x", "", &format!("https://i.scdn.co/image/ab67616d000082c1{tail}"), "https://i.scdn.co/image/жжжжжжжжжжжжжжжжжжжж"] {
            assert_eq!(largest(none), None, "{none}");
        }
    }

    #[tokio::test]
    async fn the_folder_of_covers_stays_small() {
        let dir = tempfile::tempdir().unwrap();
        let p = Pictures { dir: dir.path().join("covers") };
        for (i, name) in ["old", "middle", "new"].iter().enumerate() {
            let path = p.path(name);
            user_data::write_whole(&path, &[1; 100]).unwrap();
            let time = SystemTime::now() - Duration::from_secs(10_000 - i as u64 * 1000);
            fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        }
        assert_eq!((p.size(), p.get("new").await), (300, Some(vec![1; 100])));
        p.trim(250);
        assert_eq!((p.size(), p.get("old").await, p.get("middle").await.is_some()), (200, None, true));
        p.clear().unwrap();
        p.clear().unwrap();
        assert_eq!(p.size(), 0);
    }
}
