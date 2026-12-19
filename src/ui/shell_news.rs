//! Lightweight one-shot gaming RSS/Atom news fetcher with zero extra dependencies.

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
}

/// Fetch up to `MAX_NEWS_ITEMS` gaming headlines once in the background.
/// Silently does nothing when offline; thread and runtime exit immediately after.
pub(crate) fn spawn_fetch(slot: Arc<Mutex<Option<Vec<NewsItem>>>>, region: NewsRegion) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let items = rt.block_on(fetch_all(region));
        if !items.is_empty() {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(items);
            }
        }
    });
}

async fn fetch_all(region: NewsRegion) -> Vec<NewsItem> {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent("NanoLauncher/1.0")
        .build()
    else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(MAX_NEWS_ITEMS);
    for &(source, url) in region.feeds() {
        if out.len() >= MAX_NEWS_ITEMS {
            break;
        }
        let Ok(resp) = client.get(url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(body) = resp.text().await else {
            continue;
        };
        let remaining = (MAX_NEWS_ITEMS - out.len()).min(PER_FEED_LIMIT);
        out.extend(parse_feed(&body, source, remaining));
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
        items.push(NewsItem {
            title,
            source: source.to_string(),
            link,
        });
    }
    items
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
    let trimmed = raw.trim();
    let inner = if let Some(rest) = trimmed.strip_prefix("<![CDATA[") {
        rest.strip_suffix("]]>").unwrap_or(rest)
    } else {
        trimmed
    };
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
}
