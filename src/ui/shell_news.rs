//! Lightweight one-shot gaming RSS/Atom news fetcher with zero extra dependencies
//! beyond the app's existing HTTP and image crates. Headlines, summaries, dates and
//! small cached thumbnails are fetched once in the background for the Home news list.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GLOBAL_FEEDS: [(&str, &str); 2] = [
    ("Gematsu", "https://www.gematsu.com/feed"),
    ("Time Extension", "https://www.timeextension.com/feeds/latest"),
];
const ID_FEEDS: [(&str, &str); 2] = [
    ("Jagat Play", "https://jagatplay.com/feed/"),
    ("Gamebrott", "https://gamebrott.com/feed/"),
];
const MAX_NEWS_ITEMS: usize = 4;
const PER_FEED_LIMIT: usize = 2;
const SUMMARY_MAX_CHARS: usize = 180;
const NEWS_THUMB_W: u32 = 320;
const NEWS_THUMB_H: u32 = 180;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewsRegion {
    Global,
    Indonesian,
}

impl NewsRegion {
    pub(crate) fn from_config(s: &str) -> Self {
        if s.eq_ignore_ascii_case("indonesian") || s.eq_ignore_ascii_case("id") {
            Self::Indonesian
        } else {
            Self::Global
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Global => "Global",
            Self::Indonesian => "Indonesian",
        }
    }

    pub(crate) fn feeds(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Global => &GLOBAL_FEEDS,
            Self::Indonesian => &ID_FEEDS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewsItem {
    pub title: String,
    pub source: String,
    pub link: String,
    pub summary: String,
    /// Human readable publish date such as "Dec 19, 2026" (empty if the feed had none).
    pub date: String,
    pub image_url: Option<String>,
    /// Cached 320x180 copy of the thumbnail, when one could be downloaded.
    pub image_path: Option<PathBuf>,
}

/// Fetch up to `MAX_NEWS_ITEMS` gaming headlines and their thumbnails once in the
/// background. Silently does nothing when offline; thread and runtime exit immediately after.
pub(crate) fn spawn_fetch(
    slot: Arc<Mutex<Option<Vec<NewsItem>>>>,
    region: NewsRegion,
    cache_dir: PathBuf,
) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let items = rt.block_on(fetch_all(region, &cache_dir));
        if !items.is_empty() {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(items);
            }
        }
    });
}

async fn fetch_all(region: NewsRegion, cache_dir: &Path) -> Vec<NewsItem> {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent("NanoLauncher/1.0")
        .build()
    else {
        return Vec::new();
    };

    // Fetch regional feeds concurrently so one slow source never blocks the other.
    let mut feed_jobs = tokio::task::JoinSet::new();
    for (order, &(source, url)) in region.feeds().iter().enumerate() {
        let client = client.clone();
        feed_jobs.spawn(async move {
            let resp = client.get(url).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let body = resp.text().await.ok()?;
            Some((order, parse_feed(&body, source, PER_FEED_LIMIT)))
        });
    }
    let mut results = Vec::new();
    while let Some(done) = feed_jobs.join_next().await {
        if let Ok(Some(batch)) = done {
            results.push(batch);
        }
    }
    results.sort_by_key(|(order, _)| *order);

    let mut out = Vec::with_capacity(MAX_NEWS_ITEMS);
    for (_, batch) in results {
        let remaining = MAX_NEWS_ITEMS.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        out.extend(batch.into_iter().take(remaining));
    }

    // Download and downscale thumbnails in parallel. The cache keeps navigation and
    // later launches instant, and 320x180 copies keep decoded memory tiny.
    let urls: Vec<Option<String>> = out.iter().map(|i| i.image_url.clone()).collect();
    let mut jobs = tokio::task::JoinSet::new();
    for (index, url) in urls.into_iter().enumerate() {
        let Some(url) = url else { continue };
        let client = client.clone();
        let cache_dir = cache_dir.to_path_buf();
        jobs.spawn(async move { (index, cache_image(&client, &cache_dir, &url).await) });
    }
    while let Some(done) = jobs.join_next().await {
        if let Ok((index, Some(path))) = done {
            if let Some(item) = out.get_mut(index) {
                item.image_path = Some(path);
            }
        }
    }
    out
}

/// Open an external HTTP(S) news link in the user's default browser.
pub(crate) fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

pub(crate) fn parse_feed(xml: &str, source: &str, max_items: usize) -> Vec<NewsItem> {
    let mut items = Vec::with_capacity(max_items);
    let (open_tag, close_tag, is_atom) = if xml.contains("<item>") || xml.contains("<item ") {
        ("<item", "</item>", false)
    } else if xml.contains("<entry>") || xml.contains("<entry ") {
        ("<entry", "</entry>", true)
    } else {
        return items;
    };

    let mut rest = xml;
    while items.len() < max_items {
        let Some(start) = rest.find(open_tag) else { break };
        let after_start = &rest[start..];
        let Some(end) = after_start.find(close_tag) else { break };
        let block = &after_start[..end];
        rest = &after_start[end + close_tag.len()..];

        let title = extract_tag(block, "title").map(clean_text).unwrap_or_default();
        let link = if is_atom {
            extract_atom_link(block)
                .or_else(|| extract_tag(block, "link"))
                .map(clean_text)
                .unwrap_or_default()
        } else {
            extract_tag(block, "link")
                .map(clean_text)
                .unwrap_or_default()
        };

        if title.is_empty() || !(link.starts_with("https://") || link.starts_with("http://")) {
            continue;
        }

        let summary_raw = first_tag(block, &["description", "summary", "content:encoded", "content"])
            .unwrap_or("");
        let summary = summarize(summary_raw);
        let date = extract_date(block);
        let image_url = extract_image_url(block, summary_raw);
        items.push(NewsItem {
            title,
            source: source.to_string(),
            link,
            summary,
            date,
            image_url,
            image_path: None,
        });
    }
    items
}

fn first_tag<'a>(block: &'a str, tags: &[&str]) -> Option<&'a str> {
    tags.iter().find_map(|tag| extract_tag(block, tag))
}

fn extract_date(block: &str) -> String {
    let raw = first_tag(block, &["pubDate", "published", "updated", "dc:date"])
        .map(clean_text)
        .unwrap_or_default();
    if raw.is_empty() {
        return raw;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(&raw) {
        return dt.format("%b %-d, %Y").to_string();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&raw) {
        return dt.format("%b %-d, %Y").to_string();
    }
    raw
}

fn extract_image_url(block: &str, raw_summary: &str) -> Option<String> {
    let from_tags = tag_attr(block, "media:thumbnail", "url")
        .filter(|u| is_http_url(u))
        .or_else(|| {
            tag_attr(block, "enclosure", "url").filter(|u| {
                is_http_url(u)
                    && (tag_attr(block, "enclosure", "type")
                        .map(|t| t.to_ascii_lowercase().starts_with("image/"))
                        .unwrap_or(false)
                        || is_image_url(u))
            })
        })
        .or_else(|| {
            tag_attr(block, "media:content", "url").filter(|u| {
                is_http_url(u)
                    && (tag_attr(block, "media:content", "medium")
                        .map(|m| m.eq_ignore_ascii_case("image"))
                        .unwrap_or(false)
                        || tag_attr(block, "media:content", "type")
                            .map(|t| t.to_ascii_lowercase().starts_with("image/"))
                            .unwrap_or(false)
                        || is_image_url(u))
            })
        });
    if from_tags.is_some() {
        return from_tags;
    }
    // Many WordPress feeds put the lead image in the description, sometimes only there.
    let content = extract_tag(block, "content:encoded").unwrap_or("");
    [content, raw_summary].iter().find_map(|raw| {
        let decoded = decode_entities(unwrap_cdata(raw));
        tag_attr(&decoded, "img", "src")
            .filter(|u| is_http_url(u))
            .or_else(|| tag_attr(&decoded, "img", "data-src").filter(|u| is_http_url(u)))
    })
}

fn is_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn is_image_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".gif"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

fn summarize(raw: &str) -> String {
    let decoded = decode_entities(unwrap_cdata(raw));
    let text = strip_html(&decoded);
    truncate_text(&text, SUMMARY_MAX_CHARS)
}

fn unwrap_cdata(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("<![CDATA[") {
        rest.strip_suffix("]]>").unwrap_or(rest)
    } else {
        trimmed
    }
}

/// Drop HTML/XML tags (including embedded `<img>` lead images) and collapse whitespace.
fn strip_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    if let Some(pos) = cut.rfind(' ') {
        format!("{}…", cut[..pos].trim_end())
    } else {
        format!("{cut}…")
    }
}

/// Read an attribute such as `url="..."` from every `<tag ...>` occurrence in `block`.
fn tag_attr(block: &str, tag: &str, attr: &str) -> Option<String> {
    let needle = format!("<{tag}");
    let mut rest = block;
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        let boundary = after
            .chars()
            .next()
            .map(|c| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(false);
        if !boundary {
            rest = after;
            continue;
        }
        let end = after.find('>').unwrap_or(after.len());
        let tag_text = &after[..end];
        if let Some(value) = attr_value(tag_text, attr) {
            return Some(value);
        }
        if end >= after.len() {
            break;
        }
        rest = &after[end + 1..];
    }
    None
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let needle = attr.as_bytes();
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        let matches = &bytes[i..i + needle.len()] == needle
            && (i == 0 || bytes[i - 1].is_ascii_whitespace());
        if matches {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    let start = j + 1;
                    let mut k = start;
                    while k < bytes.len() && bytes[k] != quote {
                        k += 1;
                    }
                    if k <= bytes.len() {
                        return Some(decode_entities(&tag[start..k]));
                    }
                } else {
                    let start = j;
                    let mut k = start;
                    while k < bytes.len() && !bytes[k].is_ascii_whitespace() && bytes[k] != b'>' {
                        k += 1;
                    }
                    return Some(decode_entities(&tag[start..k]));
                }
            }
        }
        i += 1;
    }
    None
}

/// Cache path for a thumbnail URL under the app's cache folder.
pub(crate) fn cache_file(cache_dir: &Path, url: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    let digest = hasher.finalize();
    let name: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    cache_dir.join(format!("{name}.jpg"))
}

async fn cache_image(client: &reqwest::Client, cache_dir: &Path, url: &str) -> Option<PathBuf> {
    if !is_http_url(url) {
        return None;
    }
    let out = cache_file(cache_dir, url);
    if out.is_file() {
        return Some(out);
    }
    std::fs::create_dir_all(cache_dir).ok()?;
    let referer = url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(host, _)| format!("https://{host}/"))
        .unwrap_or_default();
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(6))
        .header(
            reqwest::header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .header(
            reqwest::header::ACCEPT,
            "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
        )
        .header(reqwest::header::REFERER, referer)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let img = image::load_from_memory(&bytes).ok()?;
    let small = img
        .resize_to_fill(
            NEWS_THUMB_W,
            NEWS_THUMB_H,
            image::imageops::FilterType::Triangle,
        )
        .to_rgb8();
    small.save_with_format(&out, image::ImageFormat::Jpeg).ok()?;
    Some(out)
}

fn extract_tag<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = block.find(&open)?;
    let after_open = &block[start + open.len()..];
    let gt = after_open.find('>')?;
    let content = &after_open[gt + 1..];
    let end = content.find(&close)?;
    Some(&content[..end])
}

fn extract_atom_link(block: &str) -> Option<&str> {
    let mut rest = block;
    while let Some(pos) = rest.find("<link") {
        let after = &rest[pos..];
        let Some(end) = after.find('>') else { break };
        let tag = &after[..end];
        rest = &after[end + 1..];
        if let Some(href_pos) = tag.find("href=") {
            let val = &tag[href_pos + 5..];
            let quote = val.chars().next()?;
            if quote == '"' || quote == '\'' {
                let inner = &val[1..];
                let close = inner.find(quote)?;
                return Some(&inner[..close]);
            }
        }
    }
    None
}

fn clean_text(raw: &str) -> String {
    let inner = unwrap_cdata(raw);
    decode_entities(inner.trim())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push_str(&rest[amp..]);
            return out;
        };
        let entity = &after[..semi];
        if entity.len() > 10 {
            out.push('&');
            rest = after;
            continue;
        }
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "#39" => Some('\''),
            "nbsp" => Some(' '),
            "hellip" => Some('…'),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "lsquo" => Some('‘'),
            "rsquo" => Some('’'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "copy" => Some('©'),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rss_with_cdata_and_entities() {
        let xml = r#"
        <rss><channel>
          <item>
            <title><![CDATA[Metaphor &amp; Persona&#8217;s Next Chapter]]></title>
            <link>https://example.com/news/1</link>
          </item>
          <item>
            <title>Unsafe link skipped</title>
            <link>javascript:alert(1)</link>
          </item>
          <item>
            <title>Second valid item</title>
            <link>https://example.com/news/2</link>
          </item>
        </channel></rss>"#;
        let items = parse_feed(xml, "Gematsu", 2);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Metaphor & Persona\u{2019}s Next Chapter");
        assert_eq!(items[0].source, "Gematsu");
        assert_eq!(items[0].link, "https://example.com/news/1");
        assert_eq!(items[1].title, "Second valid item");
    }

    #[test]
    fn parses_atom_entries() {
        let xml = r#"
        <feed>
          <entry>
            <title>PS2 Classic &quot;ICO&quot; Retrospective</title>
            <link rel="alternate" href="https://example.com/ico" />
          </entry>
        </feed>"#;
        let items = parse_feed(xml, "Time Extension", 2);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "PS2 Classic \"ICO\" Retrospective");
        assert_eq!(items[0].link, "https://example.com/ico");
    }

    #[test]
    fn extracts_summary_date_and_lead_image_from_rss() {
        let xml = r#"
        <rss><channel><item>
          <title>Jujutsu Kaisen Rumble adds Panda</title>
          <link>https://www.gematsu.com/news/rumble</link>
          <pubDate>Sat, 19 Dec 2026 07:00:07 +0000</pubDate>
          <description><![CDATA[<img src="https://www.gematsu.com/img/rumble.jpg" /> Panda and Aoi Todo will be playable in the survival game &hellip;]]></description>
        </item></channel></rss>"#;
        let items = parse_feed(xml, "Gematsu", 1);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].date, "Dec 19, 2026");
        assert_eq!(
            items[0].summary,
            "Panda and Aoi Todo will be playable in the survival game …"
        );
        assert_eq!(
            items[0].image_url.as_deref(),
            Some("https://www.gematsu.com/img/rumble.jpg")
        );
        assert!(items[0].image_path.is_none());
    }

    #[test]
    fn prefers_media_thumbnail_and_strips_html_summary() {
        let xml = r#"
        <feed><entry>
          <title>Retrospective</title>
          <link rel="alternate" href="https://www.timeextension.com/feature" />
          <published>2026-12-19T20:00:00Z</published>
          <summary><![CDATA[<p><strong>"Too early".</strong></p><p>No, you are not suffering d&#233;j&#224; vu.</p>]]></summary>
          <media:content url="https://images.timeextension.com/large.jpg" medium="image" />
          <media:thumbnail url="https://images.timeextension.com/small.jpg" />
        </entry></feed>"#;
        let items = parse_feed(xml, "Time Extension", 1);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].date, "Dec 19, 2026");
        assert_eq!(items[0].summary, "\"Too early\". No, you are not suffering déjà vu.");
        assert_eq!(
            items[0].image_url.as_deref(),
            Some("https://images.timeextension.com/small.jpg")
        );
    }

    #[test]
    fn skips_video_media_content_without_thumbnail() {
        let xml = r#"
        <rss><channel><item>
          <title>Video item</title>
          <link>https://gamebrott.com/video</link>
          <media:content url="https://www.youtube.com/embed/abc" medium="video" />
          <description><![CDATA[Short summary.]]></description>
        </item></channel></rss>"#;
        let items = parse_feed(xml, "Gamebrott", 1);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].summary, "Short summary.");
        assert!(items[0].image_url.is_none());
    }

    #[test]
    fn cache_file_is_stable_and_distinct() {
        let dir = Path::new("/tmp/cache");
        let a = cache_file(dir, "https://example.com/a.jpg");
        let b = cache_file(dir, "https://example.com/a.jpg");
        let c = cache_file(dir, "https://example.com/b.jpg");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.extension().and_then(|e| e.to_str()), Some("jpg"));
    }
}
