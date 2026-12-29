//! Keyless game metadata lookup via Hasheous (public MCP + ByHash API)
//! paired with libretro-thumbnails (GitHub Raw) for box art and screenshots.
//! Zero Twitch account, zero API keys, zero extra crate dependencies.

use crate::rom::rawg::{RawgGame, RawgImage};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

const HASHEOUS_MCP: &str = "https://hasheous.org/api/v1/Mcp";
const HASHEOUS_BY_HASH: &str = "https://hasheous.org/api/v1/Lookup/ByHash/md5";
const HASHEOUS_TGDB_IMAGES: &str = "https://hasheous.org/api/v1/MetadataProxy/TheGamesDB/Games/Images";
const HASHEOUS_TGDB_IMAGE_BASE: &str = "https://hasheous.org/api/v1/MetadataProxy/TheGamesDB/Images/large";
const LIBRETRO_RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails";

/// Map Nano's IGDB-style platform id to the Hasheous DAT platform name.
pub fn hasheous_platform_name(platform_id: Option<u32>) -> Option<&'static str> {
    match platform_id? {
        8 => Some("Sony - PlayStation 2"),
        7 | 10 => Some("Sony - PlayStation"),
        38 => Some("Sony - PlayStation Portable"),
        21 | 2 => Some("Nintendo - GameCube"),
        37 => Some("Nintendo - Nintendo 3DS"),
        _ => None,
    }
}

/// Map Nano's IGDB-style platform id (or a Hasheous platform name) to the
/// `libretro-thumbnails` GitHub repository name.
pub fn libretro_repo_for_platform(platform_id: Option<u32>, platform_name: &str) -> Option<&'static str> {
    if let Some(id) = platform_id {
        let mapped = match id {
            8 => Some("Sony_-_PlayStation_2"),
            7 | 10 => Some("Sony_-_PlayStation"),
            38 => Some("Sony_-_PlayStation_Portable"),
            21 | 2 => Some("Nintendo_-_GameCube"),
            37 => Some("Nintendo_-_Nintendo_3DS"),
            _ => None,
        };
        if mapped.is_some() {
            return mapped;
        }
    }
    let lower = platform_name.to_ascii_lowercase();
    if lower.contains("playstation 2") {
        Some("Sony_-_PlayStation_2")
    } else if lower.contains("playstation portable") || lower.contains("psp") {
        Some("Sony_-_PlayStation_Portable")
    } else if lower.contains("playstation") {
        Some("Sony_-_PlayStation")
    } else if lower.contains("gamecube") {
        Some("Nintendo_-_GameCube")
    } else if lower.contains("3ds") {
        Some("Nintendo_-_Nintendo_3DS")
    } else {
        None
    }
}
/// RetroArch thumbnail filename rule: replace `& * / : " < > ? \ |` with `_`.
pub fn sanitize_libretro_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '&' | '*' | '/' | ':' | '"' | '<' | '>' | '?' | '\\' | '|' => '_',
            other => other,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Percent-encode a filename path segment for `raw.githubusercontent.com`.
pub fn encode_path_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'(' | b')' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(char::from_digit((b >> 4) as u32, 16).unwrap().to_ascii_uppercase());
                out.push(char::from_digit((b & 0x0f) as u32, 16).unwrap().to_ascii_uppercase());
            }
        }
    }
    out
}
/// Build candidate PNG URLs for a libretro-thumbnails folder (`Named_Boxarts` or `Named_Snaps`).
pub fn libretro_candidates(repo: &str, folder: &str, rom_stem: Option<&str>, title: &str) -> Vec<String> {
    let mut names = Vec::with_capacity(6);
    if let Some(stem) = rom_stem.map(str::trim).filter(|s| !s.is_empty()) {
        names.push(sanitize_libretro_name(stem));
    }
    let clean = sanitize_libretro_name(title);
    for suffix in [" (USA)", " (Europe)", " (World)", " (Japan)", ""] {
        let candidate = format!("{clean}{suffix}");
        if !candidate.is_empty() && !names.contains(&candidate) {
            names.push(candidate);
        }
    }
    names
        .into_iter()
        .map(|n| format!("{LIBRETRO_RAW}/{repo}/master/{folder}/{}.png", encode_path_segment(&n)))
        .collect()
}

/// Return the first URL from `candidates` that responds with HTTP 2xx to a HEAD probe.
async fn first_existing_url(http: &Client, candidates: Vec<String>) -> Option<String> {
    for url in candidates {
        let Ok(resp) = http
            .head(&url)
            .timeout(Duration::from_secs(4))
            .header("User-Agent", "Nano-Launcher")
            .send()
            .await
        else {
            continue;
        };
        if resp.status().is_success() {
            return Some(url);
        }
    }
    None
}
fn region_rank(country: &str) -> u8 {
    match country.to_ascii_uppercase().as_str() {
        "US" | "USA" => 0,
        "EU" | "EUROPE" => 1,
        "WORLD" | "WLD" => 2,
        "JP" | "JPN" | "JAPAN" => 3,
        _ => 4,
    }
}

fn strip_ext(filename: &str) -> &str {
    let lower = filename.to_ascii_lowercase();
    for ext in [".iso", ".chd", ".cso", ".bin", ".cue", ".rvz", ".gcm", ".3ds", ".cia", ".apk", ".zip", ".7z"] {
        if lower.ends_with(ext) {
            return &filename[..filename.len() - ext.len()];
        }
    }
    filename
}

fn clean_ai_description(raw: &str) -> Option<String> {
    let lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let joined = lines.join(" ").trim().to_string();
    (!joined.is_empty()).then_some(joined)
}

#[derive(Debug, Clone)]
struct HasheousHit {
    id: i64,
    name: String,
    platform_name: String,
    country: String,
    year: Option<i64>,
    md5: Option<String>,
    rom_stem: Option<String>,
    description: Option<String>,
}
fn parse_mcp_games(envelope: &Value) -> Vec<HasheousHit> {
    let text = envelope
        .pointer("/result/content/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let payload: Value = if !text.is_empty() {
        serde_json::from_str(text).unwrap_or(Value::Null)
    } else {
        envelope
            .pointer("/result/structuredContent")
            .cloned()
            .unwrap_or(Value::Null)
    };
    let Some(games) = payload.get("games").and_then(|g| g.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for g in games {
        let Some(name) = g.get("name").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let id = g.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let platform_name = g
            .pointer("/platform/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let country = g.get("country").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let year = g.get("year").and_then(|v| v.as_i64());
        let first_rom = g.get("roms").and_then(|r| r.as_array()).and_then(|a| a.first());
        let md5 = first_rom
            .and_then(|r| r.get("md5"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let rom_stem = first_rom
            .and_then(|r| r.get("name"))
            .and_then(|v| v.as_str())
            .map(|n| strip_ext(n).to_string());
        let desc = g
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|d| !d.is_empty() && !d.eq_ignore_ascii_case(name))
            .map(str::to_string);
        out.push(HasheousHit {
            id,
            name: name.to_string(),
            platform_name,
            country,
            year,
            md5,
            rom_stem,
            description: desc,
        });
    }
    out
}
async fn mcp_search(http: &Client, name: &str, platform: Option<&str>) -> Result<Vec<HasheousHit>, String> {
    let mut args = json!({
        "name": name,
        "limit": 10,
        "includeRoms": true,
    });
    if let Some(p) = platform {
        args["platform"] = json!(p);
    }
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "hasheous_search_games",
            "arguments": args
        }
    });
    let resp = http
        .post(HASHEOUS_MCP)
        .timeout(Duration::from_secs(8))
        .header("User-Agent", "Nano-Launcher")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Hasheous request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Hasheous said {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Hasheous JSON error: {e}"))?;
    Ok(parse_mcp_games(&val))
}
#[derive(Debug, Default)]
struct HashDetails {
    igdb_id: Option<i32>,
    tgdb_id: Option<String>,
    summary: Option<String>,
}

async fn lookup_by_md5(http: &Client, md5: &str) -> HashDetails {
    let url = format!("{HASHEOUS_BY_HASH}/{md5}");
    let Ok(resp) = http
        .get(&url)
        .timeout(Duration::from_secs(6))
        .header("User-Agent", "Nano-Launcher")
        .send()
        .await
    else {
        return HashDetails::default();
    };
    if !resp.status().is_success() {
        return HashDetails::default();
    }
    let Ok(val) = resp.json::<Value>().await else {
        return HashDetails::default();
    };
    parse_by_hash(&val)
}

fn parse_by_hash(val: &Value) -> HashDetails {
    let metadata = val.get("metadata").and_then(|m| m.as_array());
    let igdb_id = metadata
        .into_iter()
        .flatten()
        .find(|m| {
            m.get("source").and_then(|s| s.as_str()) == Some("IGDB")
                && m.get("status").and_then(|s| s.as_str()) == Some("Mapped")
        })
        .and_then(|m| m.get("id").and_then(|i| i.as_str()))
        .and_then(|s| s.parse::<i32>().ok());
    let tgdb_id = metadata
        .into_iter()
        .flatten()
        .find(|m| {
            m.get("source")
                .and_then(|s| s.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("TheGamesDb"))
                && m.get("status").and_then(|s| s.as_str()) == Some("Mapped")
        })
        .and_then(|m| m.get("id").and_then(|i| i.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let summary = val
        .get("attributes")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .find(|a| a.get("attributeName").and_then(|n| n.as_str()) == Some("AIDescription"))
        .and_then(|a| a.get("value").and_then(|v| v.as_str()))
        .and_then(clean_ai_description);
    HashDetails {
        igdb_id,
        tgdb_id,
        summary,
    }
}

fn parse_tgdb_proxy_images(val: &Value, tgdb_id: &str) -> (Option<String>, Option<String>) {
    let Some(list) = val
        .get("data")
        .and_then(|d| d.get("images"))
        .and_then(|imgs| imgs.get(tgdb_id))
        .and_then(|arr| arr.as_array())
    else {
        return (None, None);
    };

    let full_url = |entry: &Value| -> Option<String> {
        let name = entry
            .get("filename")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().trim_start_matches('/'))
            .filter(|s| !s.is_empty())?;
        Some(format!("{HASHEOUS_TGDB_IMAGE_BASE}/{name}"))
    };

    let cover = list
        .iter()
        .find(|e| {
            e.get("type").and_then(|t| t.as_str()) == Some("boxart")
                && e.get("side")
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("front"))
        })
        .or_else(|| list.iter().find(|e| e.get("type").and_then(|t| t.as_str()) == Some("boxart")))
        .and_then(full_url);

    let banner = list
        .iter()
        .find(|e| e.get("type").and_then(|t| t.as_str()) == Some("fanart"))
        .or_else(|| {
            list.iter()
                .find(|e| e.get("type").and_then(|t| t.as_str()) == Some("screenshot"))
        })
        .or_else(|| {
            list.iter()
                .find(|e| e.get("type").and_then(|t| t.as_str()) == Some("banner"))
        })
        .and_then(full_url);

    (cover, banner)
}

async fn fetch_tgdb_proxy_art(http: &Client, tgdb_id: &str) -> (Option<RawgImage>, Option<RawgImage>) {
    let url = format!("{HASHEOUS_TGDB_IMAGES}?id={tgdb_id}");
    let Ok(resp) = http
        .get(&url)
        .timeout(Duration::from_secs(6))
        .header("User-Agent", "Nano-Launcher")
        .send()
        .await
    else {
        return (None, None);
    };
    if !resp.status().is_success() {
        return (None, None);
    }
    let Ok(val) = resp.json::<Value>().await else {
        return (None, None);
    };
    let (cover, banner) = parse_tgdb_proxy_images(&val, tgdb_id);
    (
        cover.map(|url| RawgImage { url }),
        banner.map(|url| RawgImage { url }),
    )
}

/// Search Hasheous by name (and optional IGDB-style platform id), enrich hits via
/// `ByHash` + Hasheous's keyless TheGamesDB image proxy, and fall back to
/// `libretro-thumbnails` when Hasheous has no mapped artwork.
pub async fn search_games(
    http: &Client,
    query: &str,
    platform_id: Option<u32>,
) -> Result<Vec<RawgGame>, String> {
    let platform_name = hasheous_platform_name(platform_id);
    let mut hits = if let Some(p) = platform_name {
        mcp_search(http, query, Some(p)).await.unwrap_or_default()
    } else {
        Vec::new()
    };
    if hits.is_empty() {
        hits = mcp_search(http, query, None).await?;
    }
    if hits.is_empty() {
        return Ok(Vec::new());
    }

    // Prefer standard disc/cart dumps over PSN .pkg entries, and US/EU/World over JP.
    hits.sort_by_key(|h| {
        let is_psn = h.platform_name.to_ascii_lowercase().contains("psn")
            || h.rom_stem
                .as_deref()
                .map(|s| s.to_ascii_lowercase().ends_with(".pkg"))
                .unwrap_or(false);
        (u8::from(is_psn), region_rank(&h.country))
    });
    let mut seen = HashSet::new();
    let mut unique = Vec::with_capacity(6);
    for hit in hits {
        let key = (hit.name.to_ascii_lowercase(), hit.platform_name.to_ascii_lowercase());
        if seen.insert(key) {
            unique.push(hit);
        }
        if unique.len() >= 6 {
            break;
        }
    }

    let download_art = crate::rom::rawg::download_covers();
    let mut join_set = tokio::task::JoinSet::new();
    for (idx, hit) in unique.into_iter().enumerate() {
        let http = http.clone();
        join_set.spawn(async move {
            let details = match hit.md5.as_deref() {
                Some(md5) => lookup_by_md5(&http, md5).await,
                None => HashDetails::default(),
            };
            let (mut cover, mut banner) = if download_art {
                if let Some(tgdb_id) = details.tgdb_id.as_deref() {
                    fetch_tgdb_proxy_art(&http, tgdb_id).await
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };

            if download_art && (cover.is_none() || (idx == 0 && banner.is_none())) {
                if let Some(repo) = libretro_repo_for_platform(platform_id, &hit.platform_name) {
                    if cover.is_none() {
                        cover = first_existing_url(
                            &http,
                            libretro_candidates(repo, "Named_Boxarts", hit.rom_stem.as_deref(), &hit.name),
                        )
                        .await
                        .map(|url| RawgImage { url });
                    }
                    if idx == 0 && banner.is_none() {
                        banner = first_existing_url(
                            &http,
                            libretro_candidates(repo, "Named_Snaps", hit.rom_stem.as_deref(), &hit.name),
                        )
                        .await
                        .map(|url| RawgImage { url });
                    }
                }
            }

            (
                idx,
                RawgGame {
                    id: details.igdb_id.unwrap_or_else(|| hit.id.min(i32::MAX as i64) as i32),
                    title: hit.name,
                    summary: details.summary.or(hit.description),
                    genres: None,
                    rating: None,
                    cover,
                    banner,
                    released: hit.year.map(|y| format!("{y}-01-01")),
                },
            )
        });
    }

    let mut indexed = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok(item) = res {
            indexed.push(item);
        }
    }
    indexed.sort_by_key(|(idx, _)| *idx);
    Ok(indexed.into_iter().map(|(_, g)| g).collect())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_and_encodes_libretro_names() {
        assert_eq!(sanitize_libretro_name("Ratchet & Clank: Going Commando"), "Ratchet _ Clank_ Going Commando");
        assert_eq!(
            encode_path_segment("God of War (USA)"),
            "God%20of%20War%20(USA)"
        );
    }

    #[test]
    fn builds_boxart_candidates_with_rom_stem_first() {
        let urls = libretro_candidates(
            "Sony_-_PlayStation_2",
            "Named_Boxarts",
            Some("God of War (USA)"),
            "God of War",
        );
        assert_eq!(
            urls[0],
            "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_2/master/Named_Boxarts/God%20of%20War%20(USA).png"
        );
        assert!(urls.iter().any(|u| u.ends_with("/God%20of%20War.png")));
    }

    #[test]
    fn maps_platforms_to_libretro_repos() {
        assert_eq!(libretro_repo_for_platform(Some(8), ""), Some("Sony_-_PlayStation_2"));
        assert_eq!(libretro_repo_for_platform(None, "Sony - PlayStation Portable"), Some("Sony_-_PlayStation_Portable"));
        assert_eq!(libretro_repo_for_platform(Some(21), ""), Some("Nintendo_-_GameCube"));
    }

    #[test]
    fn parses_mcp_and_by_hash_payloads() {
        let envelope = json!({
            "result": {
                "content": [{
                    "type": "text",
                    "text": r#"{"games":[{"id":989985,"name":"God of War","description":"God of War","country":"US","platform":{"name":"Sony - PlayStation 2"},"roms":[{"name":"God of War (USA).iso","md5":"7dd68e0f5964abcf8282fc4e1ad41400"}]}]}"#
                }]
            }
        });
        let hits = parse_mcp_games(&envelope);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rom_stem.as_deref(), Some("God of War (USA)"));
        assert_eq!(hits[0].md5.as_deref(), Some("7dd68e0f5964abcf8282fc4e1ad41400"));

        let by_hash = json!({
            "metadata": [
                {"source": "IGDB", "id": "549", "status": "Mapped"},
                {"source": "TheGamesDb", "id": "26", "status": "Mapped"}
            ],
            "attributes": [{"attributeName": "AIDescription", "value": "## Synopsis\n\nEmbark as Kratos."}]
        });
        let details = parse_by_hash(&by_hash);
        assert_eq!(details.igdb_id, Some(549));
        assert_eq!(details.tgdb_id.as_deref(), Some("26"));
        assert_eq!(details.summary.as_deref(), Some("Embark as Kratos."));

        let proxy_images = json!({
            "data": {
                "images": {
                    "26": [
                        {"type": "boxart", "side": "back", "filename": "boxart/back/26-2.jpg"},
                        {"type": "boxart", "side": "front", "filename": "boxart/front/26-2.jpg"},
                        {"type": "fanart", "side": "", "filename": "fanart/26-1.jpg"}
                    ]
                }
            }
        });
        let (cover, banner) = parse_tgdb_proxy_images(&proxy_images, "26");
        assert_eq!(
            cover.as_deref(),
            Some("https://hasheous.org/api/v1/MetadataProxy/TheGamesDB/Images/large/boxart/front/26-2.jpg")
        );
        assert_eq!(
            banner.as_deref(),
            Some("https://hasheous.org/api/v1/MetadataProxy/TheGamesDB/Images/large/fanart/26-1.jpg")
        );
    }
}