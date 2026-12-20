//! Game info client: TheGamesDB (https://api.thegamesdb.net) first, RAWG.io (https://rawg.io/apidocs)
//! as the fallback. Both sit behind `RawgClient::search_games`.
//! - Auth: one API key, passed as `?key=` (set `[rawg] api_key` in nano.toml)
//! - Search: GET /api/games?search=..&platforms=15 (PS2) / 17 (PSP)
//! - Summary comes from GET /api/games/{id}
//! - Cover caching: saved to data/cache/media/{game_id}/cover.jpg
use gpui_kit::Global;
use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::io::Write;
use std::path::Path;

const BASE: &str = "https://api.rawg.io/api";
const TGDB: &str = "https://api.thegamesdb.net/v1";

static DOWNLOAD_COVERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turn cover downloads on or off for every lookup (the "Download covers" setting).
pub fn set_download_covers(on: bool) {
    DOWNLOAD_COVERS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Are covers downloaded right now?
pub fn download_covers() -> bool {
    DOWNLOAD_COVERS.load(std::sync::atomic::Ordering::Relaxed)
}

/// RAWG client configured with the user's API key.
#[derive(Debug, Clone)]
pub struct RawgClient {
    /// RAWG API key (set in nano.toml)
    pub api_key: String,
    /// TheGamesDB API key (optional). When set it is asked first.
    pub tgdb_key: String,
    http: Client,
}

impl RawgClient {
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            tgdb_key: String::new(),
            http: Client::builder()
                .pool_max_idle_per_host(8)
                .tcp_nodelay(true)
                .build()
                .unwrap_or_default(),
        }
    }

    /// Use TheGamesDB as the first source.
    pub fn with_thegamesdb(mut self, key: String) -> Self {
        self.tgdb_key = key.trim().to_string();
        self
    }

    /// Is any lookup source set up?
    pub fn has_key(&self) -> bool {
        !self.api_key.trim().is_empty() || !self.tgdb_key.trim().is_empty()
    }

    async fn tgdb_get(&self, path: &str, query: &[(&str, String)]) -> Result<serde_json::Value, RawgError> {
        let resp = self
            .http
            .get(format!("{TGDB}{path}"))
            .query(&[("apikey", self.tgdb_key.as_str())])
            .query(query)
            .header("User-Agent", "Nano-Launcher")
            .send()
            .await
            .map_err(RawgError::Http)?;
        let status = resp.status();
        let text = resp.text().await.map_err(RawgError::Http)?;
        if !status.is_success() {
            let hint = if status.as_u16() == 403 || status.as_u16() == 429 {
                " (monthly limit reached or key refused)"
            } else {
                ""
            };
            return Err(RawgError::Api(format!("TheGamesDB said {status}{hint}")));
        }
        serde_json::from_str(&text).map_err(|e| RawgError::Json(e.to_string()))
    }

    /// Genre names by id. Fetched once per run (one request) and kept.
    async fn tgdb_genres(&self) -> std::collections::HashMap<i64, String> {
        static GENRES: std::sync::Mutex<Option<std::collections::HashMap<i64, String>>> = std::sync::Mutex::new(None);
        if let Some(m) = GENRES.lock().ok().and_then(|g| g.clone()) {
            return m;
        }
        let mut map = std::collections::HashMap::new();
        if let Ok(v) = self.tgdb_get("/Genres", &[]).await {
            if let Some(obj) = v.pointer("/data/genres").and_then(|g| g.as_object()) {
                for (id, g) in obj {
                    if let (Ok(id), Some(name)) = (id.parse::<i64>(), g.get("name").and_then(|n| n.as_str())) {
                        map.insert(id, name.to_string());
                    }
                }
            }
        }
        if !map.is_empty() {
            if let Ok(mut g) = GENRES.lock() {
                *g = Some(map.clone());
            }
        }
        map
    }

    async fn tgdb_search_raw(&self, name: &str, platform: Option<u32>) -> Result<Vec<RawgGame>, RawgError> {
        let mut q = vec![
            ("name", name.to_string()),
            ("fields", "overview,genres".to_string()),
            ("include", "boxart".to_string()),
        ];
        if let Some(p) = platform {
            q.push(("filter[platform]", p.to_string()));
        }
        let v = self.tgdb_get("/Games/ByGameName", &q).await?;
        let genres = self.tgdb_genres().await;
        let base = v.pointer("/include/boxart/base_url/medium").and_then(|b| b.as_str()).unwrap_or("").to_string();
        let mut out = Vec::new();
        for g in v.pointer("/data/games").and_then(|g| g.as_array()).into_iter().flatten().take(10) {
            let Some(id) = g.get("id").and_then(|i| i.as_i64()) else { continue };
            let cover = v
                .pointer(&format!("/include/boxart/data/{id}"))
                .and_then(|a| a.as_array())
                .and_then(|a| a.iter().find(|b| b.get("side").and_then(|s| s.as_str()) == Some("front")))
                .and_then(|b| b.get("filename").and_then(|f| f.as_str()))
                .filter(|_| !base.is_empty())
                .map(|f| RawgImage { url: format!("{base}{f}") });
            let names: Vec<RawgGenre> = g
                .get("genres")
                .and_then(|x| x.as_array())
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_i64())
                .filter_map(|x| genres.get(&x).cloned())
                .map(|name| RawgGenre { name })
                .collect();
            out.push(RawgGame {
                // Negative ids tell TheGamesDB entries from RAWG ones (previews are cached by id).
                id: -(id as i32),
                title: g.get("game_title").and_then(|t| t.as_str()).unwrap_or("").trim().to_string(),
                summary: g
                    .get("overview")
                    .and_then(|o| o.as_str())
                    .map(|o| o.replace("\r\n", "\n").trim().to_string())
                    .filter(|o| !o.is_empty()),
                genres: if names.is_empty() { None } else { Some(names) },
                rating: None,
                cover,
                banner: None,
                released: g.get("release_date").and_then(|d| d.as_str()).map(str::to_string),
            });
        }
        // Entries with box art first (the order inside each group stays as sent).
        out.sort_by_key(|g| g.cover.is_none());
        Ok(out)
    }

    /// Search TheGamesDB. Platform ids come in IGDB style (8 PS2, 38 PSP, 37 3DS).
    async fn tgdb_search(&self, name: &str, platform: Option<u32>) -> Result<Vec<RawgGame>, RawgError> {
        let tgdb_platform = platform.and_then(|p| match p {
            8 => Some(11),
            38 => Some(13),
            37 => Some(4912),
            _ => None,
        });
        let mut games = Vec::new();
        if tgdb_platform.is_some() {
            games = self.tgdb_search_raw(name, tgdb_platform).await?;
        }
        if games.is_empty() {
            games = self.tgdb_search_raw(name, None).await?;
        }
        Ok(games)
    }

    /// TheGamesDB wide art (fanart, else screenshot) for the best match: one extra request.
    async fn tgdb_fanart(&self, first: &mut RawgGame) {
        let gid = (-first.id).to_string();
        let q = [("games_id", gid.clone()), ("filter[type]", "fanart,screenshot".to_string())];
        if let Ok(v) = self.tgdb_get("/Games/Images", &q).await {
            let base = v.pointer("/data/base_url/large").and_then(|b| b.as_str()).unwrap_or("");
            let list = v.pointer(&format!("/data/images/{gid}")).and_then(|a| a.as_array());
            let pick = |kind: &str| {
                list.and_then(|l| l.iter().find(|i| i.get("type").and_then(|t| t.as_str()) == Some(kind)))
                    .and_then(|i| i.get("filename").and_then(|f| f.as_str()))
            };
            if let Some(f) = pick("fanart").or_else(|| pick("screenshot")).filter(|_| !base.is_empty()) {
                first.banner = Some(RawgImage { url: format!("{base}{f}") });
            }
        }
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, RawgError> {
        let resp = self
            .http
            .get(format!("{BASE}{path}"))
            .query(&[("key", self.api_key.as_str())])
            .query(query)
            .header("User-Agent", "Nano-Launcher")
            .send()
            .await
            .map_err(RawgError::Http)?;
        let status = resp.status();
        let text = resp.text().await.map_err(RawgError::Http)?;
        if !status.is_success() {
            let msg = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| v.get("detail").or_else(|| v.get("error")).and_then(|m| m.as_str().map(str::to_string)))
                .unwrap_or_else(|| text.chars().take(120).collect());
            return Err(RawgError::Api(format!("RAWG said {status}: {msg}")));
        }
        serde_json::from_str(&text).map_err(|e| RawgError::Json(e.to_string()))
    }

    async fn search_raw(&self, name: &str, platform: Option<u32>) -> Result<Vec<RawgHit>, RawgError> {
        let mut q = vec![
            ("search", name.to_string()),
            ("search_precise", "true".to_string()),
            ("page_size", "10".to_string()),
        ];
        if let Some(p) = platform {
            q.push(("platforms", p.to_string()));
        }
        Ok(self.get_json::<RawgPage>("/games", &q).await?.results)
    }

    /// Search RAWG by game name. Platform filter: PS2 = 15, PSP = 17 (RAWG's ids; the
    /// callers pass IGDB-style 8 / 38, which are translated here). When the platform
    /// filter finds nothing, search again without it. The first hit also gets its
    /// description from the detail endpoint.
    pub async fn search_games(
        &mut self,
        query: &str,
        platform: Option<u32>,
    ) -> Result<Vec<RawgGame>, RawgError> {
        let name = clean_query(query);
        // Primary keyless provider: Hasheous (public MCP + ByHash) paired with libretro-thumbnails.
        match crate::rom::hasheous::search_games(&self.http, &name, platform).await {
            Ok(found) if !found.is_empty() => return Ok(found),
            Ok(_) => {}
            Err(_) if self.has_key() => {}
            Err(e) => return Err(RawgError::Api(e)),
        }
        if !self.tgdb_key.trim().is_empty() {
            match self.tgdb_search(&name, platform).await {
                Ok(mut found) if !found.is_empty() => {
                    // TheGamesDB has no score and its art is often portrait: when a RAWG key
                    // is set, borrow the score and the landscape banner from RAWG's best match.
                    let mut banner = None;
                    if !self.api_key.trim().is_empty() {
                        let rp = platform.map(|p| match p { 8 => 15, 38 => 17, 37 => 8, o => o });
                        let mut hits = self.search_raw(&name, rp).await.unwrap_or_default();
                        if hits.is_empty() {
                            hits = self.search_raw(&name, None).await.unwrap_or_default();
                        }
                        let score = hits.iter().find_map(|h| h.rating.filter(|r| *r > 0.0)).map(|r| r * 20.0);
                        if let Some(h) = hits.first() {
                            banner = h.background_image.clone().map(|url| RawgImage { url });
                            if banner.is_none() {
                                if let Ok(shots) = self
                                    .get_json::<RawgShots>(&format!("/games/{}/screenshots", h.id), &[])
                                    .await
                                {
                                    banner = shots.results.into_iter().next().map(|s| RawgImage { url: s.image });
                                }
                            }
                        }
                        if let Some(first) = found.first_mut() {
                            first.rating = score;
                        }
                    }
                    if let Some(first) = found.first_mut() {
                        if banner.is_some() {
                            first.banner = banner;
                        } else {
                            self.tgdb_fanart(first).await;
                        }
                    }
                    return Ok(found);
                }
                // Nothing found or the lookup failed: RAWG gets a go when it has a key.
                Ok(_) if self.api_key.trim().is_empty() => return Ok(Vec::new()),
                Err(e) if self.api_key.trim().is_empty() => return Err(e),
                _ => {}
            }
        }
        if self.api_key.trim().is_empty() {
            return Ok(Vec::new());
        }
        let rawg_platform = platform.map(|p| match p {
            8 => 15,
            38 => 17,
            37 => 8,
            other => other,
        });
        let mut hits = Vec::new();
        if rawg_platform.is_some() {
            hits = self.search_raw(&name, rawg_platform).await?;
        }
        if hits.is_empty() {
            hits = self.search_raw(&name, None).await?;
        }
        let mut games: Vec<RawgGame> = hits.into_iter().map(RawgGame::from).collect();
        if let Some(first) = games.first_mut() {
            if let Ok(d) = self.get_json::<RawgDetail>(&format!("/games/{}", first.id), &[]).await {
                first.summary = d.description_raw.filter(|t| !t.trim().is_empty());
                if first.banner.is_none() {
                    first.banner = d
                        .background_image_additional
                        .clone()
                        .or_else(|| d.background_image.clone())
                        .map(|url| RawgImage { url });
                }
                if first.cover.is_none() {
                    first.cover = d
                        .background_image
                        .or(d.background_image_additional)
                        .map(|url| RawgImage { url });
                }
            }
            // Older console games often have no background picture: use a screenshot.
            if first.cover.is_none() || first.banner.is_none() {
                if let Ok(shots) = self
                    .get_json::<RawgShots>(&format!("/games/{}/screenshots", first.id), &[])
                    .await
                {
                    let shot_url = shots.results.into_iter().next().map(|s| RawgImage { url: s.image });
                    if first.cover.is_none() {
                        first.cover = shot_url.clone();
                    }
                    if first.banner.is_none() {
                        first.banner = shot_url;
                    }
                }
            }
        }
        Ok(games)
    }
}

#[derive(Deserialize)]
struct RawgPage {
    #[serde(default)]
    results: Vec<RawgHit>,
}

#[derive(Deserialize)]
struct RawgHit {
    id: i32,
    #[serde(default)]
    name: String,
    released: Option<String>,
    background_image: Option<String>,
    rating: Option<f64>,
    #[serde(default)]
    genres: Vec<RawgGenre>,
}

#[derive(Deserialize)]
struct RawgDetail {
    description_raw: Option<String>,
    background_image: Option<String>,
    background_image_additional: Option<String>,
}

#[derive(Deserialize)]
struct RawgShots {
    #[serde(default)]
    results: Vec<RawgShot>,
}

#[derive(Deserialize)]
struct RawgShot {
    image: String,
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

impl From<RawgHit> for RawgGame {
    fn from(h: RawgHit) -> Self {
        let img = h.background_image.map(|url| RawgImage { url });
        Self {
            id: h.id,
            title: h.name,
            summary: None,
            genres: if h.genres.is_empty() { None } else { Some(h.genres) },
            rating: h.rating.filter(|r| *r > 0.0).map(|r| r * 20.0),
            cover: img.clone(),
            banner: img,
            released: h.released,
        }
    }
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
    // RAWG can resize on its side: ask for a 640px wide picture instead of the full-size one.
    let url = match image.url.split_once("/media/") {
        Some((host, rest)) if image.url.contains("media.rawg.io") && !rest.starts_with("resize/") && !rest.starts_with("crop/") => {
            format!("{host}/media/resize/640/-/{rest}")
        }
        _ => image.url.clone(),
    };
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
    let url = match image.url.split_once("/media/") {
        Some((host, rest))
            if image.url.contains("media.rawg.io")
                && !rest.starts_with("resize/")
                && !rest.starts_with("crop/") =>
        {
            format!("{host}/media/crop/600/400/{rest}")
        }
        _ => image.url.clone(),
    };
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
    fn rating_and_year_convert() {
        let hit = RawgHit {
            id: 1,
            name: "X".into(),
            released: Some("2004-11-09".into()),
            background_image: None,
            rating: Some(4.0),
            genres: vec![],
        };
        let g = RawgGame::from(hit);
        assert_eq!(g.release_year(), Some(2004));
        assert_eq!(g.rating, Some(80.0));
    }

    /// Live check against TheGamesDB. Run with `THEGAMESDB_API_KEY=... cargo test tgdb_live -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn tgdb_live_finds_box_art_and_info() {
        let key = std::env::var("THEGAMESDB_API_KEY").expect("set THEGAMESDB_API_KEY");
        let mut c = RawgClient::new(String::new()).with_thegamesdb(key);
        let games = c.search_games("God of War", Some(8)).await.unwrap();
        let first = games.first().expect("a hit");
        assert!(first.id < 0);
        assert!(first.cover.as_ref().unwrap().url.starts_with("https://cdn.thegamesdb.net/"));
        assert!(first.summary.is_some());
        assert!(first.genres.as_ref().map_or(false, |g| !g.is_empty()));
        assert_eq!(first.release_year(), Some(2005));
        let psp = c.search_games("Daxter", Some(38)).await.unwrap();
        assert!(!psp.is_empty());
        println!("{} | {:?} | banner {:?}", first.title, first.genres, first.banner);
    }

    #[test]
    fn has_key_needs_either_source() {
        assert!(!RawgClient::new(String::new()).has_key());
        assert!(RawgClient::new(String::new()).with_thegamesdb(" k ".into()).has_key());
        assert!(RawgClient::new("r".into()).has_key());
    }

    #[test]
    fn query_is_cleaned() {
        assert_eq!(clean_query("God_of_War_(USA) [v1.0]"), "God of War");
    }
}
