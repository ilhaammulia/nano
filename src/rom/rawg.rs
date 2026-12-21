//! Game metadata and art downloader client backed by Hasheous (keyless public
//! MCP + ByHash + image proxy) with libretro-thumbnails fallback.
//! - Cover caching: saved to data/cache/media/{game_id}/cover-{stamp}.jpg
use gpui_kit::Global;
use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::io::Write;
use std::path::Path;

static DOWNLOAD_COVERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turn cover downloads on or off for every lookup (the "Download covers" setting).
pub fn set_download_covers(on: bool) {
    DOWNLOAD_COVERS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Are covers downloaded right now?
pub fn download_covers() -> bool {
    DOWNLOAD_COVERS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Metadata client backed by Hasheous + libretro-thumbnails (keyless).
#[derive(Debug, Clone)]
pub struct RawgClient {
    http: Client,
}

impl RawgClient {
    pub fn new() -> Self {
        Self {
            http: Client::builder()
                .pool_max_idle_per_host(8)
                .tcp_nodelay(true)
                .build()
                .unwrap_or_default(),
        }
    }

    /// Search Hasheous by game name (with optional IGDB-style platform id) and
    /// fetch artwork from Hasheous's keyless image proxy or libretro-thumbnails.
    pub async fn search_games(
        &mut self,
        query: &str,
        platform: Option<u32>,
    ) -> Result<Vec<RawgGame>, RawgError> {
        let name = clean_query(query);
        crate::rom::hasheous::search_games(&self.http, &name, platform)
            .await
            .map_err(RawgError::Api)
    }
}

impl Default for RawgClient {
    fn default() -> Self {
        Self::new()
    }
}

/// "God_of_War_(USA) [v1.0]" -> "God of War". Removes bracketed tags and characters that
/// would break the query string.
pub fn clean_query(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in title.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            '_' | '.' | '"' | '\\' | ';' => out.push(' '),
            c => out.push(c),
        }
    }
    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() { title.replace('"', " ") } else { cleaned }
}

/// Where covers are cached (`<data dir>/cache/media/<game id>/cover.jpg`).
static DATA_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

pub fn set_data_dir(path: std::path::PathBuf) {
    let _ = DATA_DIR.set(path);
}

pub fn data_dir() -> std::path::PathBuf {
    DATA_DIR.get().cloned().unwrap_or_else(|| std::path::PathBuf::from("data"))
}

/// RAWG error types.
#[derive(Debug)]
pub enum RawgError {
    Http(reqwest::Error),
    Json(String),
    Io(String),
    NotFound,
    Api(String),
}
impl std::fmt::Display for RawgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RawgError::Http(e) => write!(f, "HTTP error: {e}"),
            RawgError::Json(e) => write!(f, "JSON parse error: {e}"),
            RawgError::Io(e) => write!(f, "IO error: {e}"),
            RawgError::NotFound => write!(f, "Game not found on RAWG"),
            RawgError::Api(m) => write!(f, "{m}"),
        }
    }
}

impl Global for RawgClient {}

/// The slice of a RAWG game Nano uses.
#[derive(Debug, Clone)]
pub struct RawgGame {
    pub id: i32,
    pub title: String,
    pub summary: Option<String>,
    pub genres: Option<Vec<RawgGenre>>,
    /// 0-100 (RAWG sends 0-5).
    pub rating: Option<f64>,
    pub cover: Option<RawgImage>,
    pub banner: Option<RawgImage>,
    pub(crate) released: Option<String>,
}

impl RawgGame {
    /// Release year from RAWG's "YYYY-MM-DD" date.
    pub fn release_year(&self) -> Option<i32> {
        self.released.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawgGenre {
    pub name: String,
}

impl std::fmt::Display for RawgGenre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}

#[derive(Debug, Clone)]
pub struct RawgImage {
    /// Full picture URL.
    pub url: String,
}

/// Download cover art from a RAWG image URL and save to `data/cache/media/{game_id}/cover-{stamp}.jpg`.
/// Returns the local path on success.
pub async fn download_cover_art(
    image: &RawgImage,
    game_id: &str,
    cache_dir: &Path,
) -> Result<std::path::PathBuf, RawgError> {
    download_media_file(image, game_id, "cover", cache_dir, true).await
}

/// Download landscape banner art from a RAWG image URL and save to `data/cache/media/{game_id}/banner-{stamp}.jpg`.
/// Returns the local path on success.
pub async fn download_banner_art(
    image: &RawgImage,
    game_id: &str,
    cache_dir: &Path,
) -> Result<std::path::PathBuf, RawgError> {
    download_media_file(image, game_id, "banner", cache_dir, false).await
}

/// Shared HTTP client for media and preview downloads to reuse a single connection pool and TLS state.
fn media_http_client() -> &'static Client {
    static HTTP: std::sync::OnceLock<Client> = std::sync::OnceLock::new();
    HTTP.get_or_init(|| {
        Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

async fn download_media_file(
    image: &RawgImage,
    game_id: &str,
    filename: &str,
    cache_dir: &Path,
    make_card: bool,
) -> Result<std::path::PathBuf, RawgError> {
    let url = image.url.clone();
    let resp = media_http_client()
        .get(&url)
        .header("User-Agent", "Nano-Launcher")
        .send()
        .await
        .map_err(RawgError::Http)?;

    if !resp.status().is_success() {
        return Err(RawgError::Api(format!("{filename} download failed ({})", resp.status())));
    }

    let media_dir = cache_dir.join("media").join(game_id);
    fs::create_dir_all(&media_dir)
        .map_err(|e| RawgError::Io(e.to_string()))?;

    // A new name every time: the picture cache is keyed by path, so rewriting the same file
    // would keep showing the old picture until restart.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_path = media_dir.join(format!("{filename}-{stamp}.jpg"));
    let bytes = resp.bytes().await.map_err(RawgError::Http)?;
    let mut file = fs::File::create(&out_path)
        .map_err(|e| RawgError::Io(e.to_string()))?;
    file.write_all(&bytes)
        .map_err(|e| RawgError::Io(e.to_string()))?;
    drop(file);
    if make_card {
        crate::rom::thumbs::make_thumb(&out_path);
    } else {
        crate::rom::thumbs::make_banner_thumbs(&out_path);
    }
    remove_old_art(&media_dir, filename, Some(&out_path));

    Ok(out_path)
}

/// Delete earlier pictures of one kind (`cover*` or `banner*`) from a game's media folder,
/// keeping `keep`. Used when a new match replaces the art.
pub fn remove_old_art(media_dir: &Path, kind: &str, keep: Option<&Path>) {
    let keep_stem = keep.and_then(|k| k.file_stem()).and_then(|s| s.to_str()).map(str::to_string);
    let Ok(rd) = fs::read_dir(media_dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with(kind) {
            continue;
        }
        if let Some(ks) = &keep_stem {
            if name.starts_with(ks.as_str()) {
                continue;
            }
        }
        let _ = fs::remove_file(e.path());
    }
}

/// Download a preview thumbnail for a metadata search result into
/// `cache_dir/rawg_preview/{url_hash}.jpg` and resize it to a compact `120x80` JPEG.
/// Keyed by image URL hash (not provider ID) so Hasheous, IGDB, TheGamesDB, and RAWG
/// results never collide on the same filename or stale GPUI image cache entry.
pub async fn download_preview_thumb(
    image: &RawgImage,
    _rawg_id: i32,
    cache_dir: &Path,
) -> Option<std::path::PathBuf> {
    let url = image.url.clone();
    let preview_dir = cache_dir.join("rawg_preview");
    fs::create_dir_all(&preview_dir).ok()?;
    let hash = {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(url.as_bytes());
        digest.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>()
    };
    let out_path = preview_dir.join(format!("{hash}.jpg"));
    if out_path.is_file() {
        return Some(out_path);
    }
    let resp = media_http_client()
        .get(&url)
        .header("User-Agent", "Nano-Launcher")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if let Ok(decoded) = image::load_from_memory(&bytes) {
        let small = decoded
            .resize(160, 160, image::imageops::FilterType::Triangle)
            .to_rgb8();
        if small
            .save_with_format(&out_path, image::ImageFormat::Jpeg)
            .is_ok()
        {
            return Some(out_path);
        }
    }
    fs::write(&out_path, &bytes).ok()?;
    Some(out_path)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_year_parses() {
        let g = RawgGame {
            id: 1,
            title: "X".into(),
            summary: None,
            genres: None,
            rating: None,
            cover: None,
            banner: None,
            released: Some("2004-11-09".into()),
        };
        assert_eq!(g.release_year(), Some(2004));
    }

    #[test]
    fn query_is_cleaned() {
        assert_eq!(clean_query("God_of_War_(USA) [v1.0]"), "God of War");
    }
}
