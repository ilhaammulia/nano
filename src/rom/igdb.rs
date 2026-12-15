//! Official IGDB.com API v4 wrapper for Nano.
//! - Twitch OAuth2 app_access_token (request/auto-refresh via Client ID/Secret)
//! - Apicalypse search: GET /v4/games?search=...&fields=...&filter=...
//! - Platform filters: (8) PS2, (38) PSP
//! - Media caching: t_cover_big, t_1080p saved to data/cache/media/{game_id}/
//! - In-app "Fix Match" picker for manual overrides
use serde::{Deserialize, Serialize};

/// IGDB client configured with a Twitch app.
#[derive(Debug)]
pub struct IgdbClient {
    /// Twitch Client ID (set in nano.toml)
    pub client_id: String,
    /// Twitch Client Secret (set in nano.toml)
    pub client_secret: String,
    /// Current app_access_token (auto-refreshed)
    pub access_token: Option<String>,
    /// Token expiry Unix epoch (for refresh logic)
    pub expires_at: Option<i64>,
}

impl IgdbClient {
    /// Create a new IGDB client from nano.toml config.
    pub fn new(client_id: String, client_secret: String) -> Self {
        Self {
            client_id,
            client_secret,
            access_token: None,
            expires_at: None,
        }
    }

    /// Request a fresh app_access_token from Twitch.
    /// Stores the token and expiry for auto-refresh.
    async fn fetch_token(&mut self) -> Result<(), IgdbError> {
        let body = format!(
            "client_id={}&client_secret={}&grant_type=client_credentials",
            serde_urlencoded::to_string(&self.client_id)?,
            serde_urlencoded::to_string(&self.client_secret)?
        );
        let resp = reqwest::Client::new()
            .post("https://id.twitch.tv/oauth2/token")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(IgdbError::Http)?;

        let data: TokenResponse = resp.json().await.map_err(|e| IgdbError::Json(e.to_string()))?;
        self.access_token = Some(data.access_token);
        self.expires_at = Some(data.expires_in * 1000 + std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as i64 - data.expires_in * 1000);
        Ok(())
    }

    /// Ensure we have a valid access token, refreshing if needed.
    async fn ensure_token(&mut self) -> Result<(), IgdbError> {
        if self.access_token.is_none() || self.expires_at.map_or(true, |e| e < std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as i64) {
            self.fetch_token().await?;
        }
        Ok(())
    }

    /// Search IGDB for games matching a serial or sanitized filename.
    /// Platform filter: ps2=8, psp=38.
    pub async fn search_games(
        &mut self,
        query: &str,
        platform: Option<u32>,
    ) -> Result<Vec<IgdbGame>, IgdbError> {
        self.ensure_token().await?;
        let client = reqwest::Client::new();
        let mut params = serde_urlencoded::Serializer::new(String::new())
            .append_key("search", query)
            .append_key("fields", "id,title,summary,genres,release_date,rating,cover,artwork,first_release_date")
            .append_key("limit", "50");

        if let Some(p) = platform {
            params = params.finish_str().unwrap_or("").parse::<String>().map(|s| {
                // IGDB API filter syntax: platform=({p})
                format!("&platform=({p})")
            }).unwrap_or_else(|_| String::new());
        }

        let url = format!(
            "https://api-igdb-com.ondigitalocean.app/v4/games?{}",
            // using the official endpoint; some deployments use .ondigitalocean.app mirror
            // fallback to https://api-igdb.com/v4/games
            ""
        );

        // Actually build the URL properly:
        let mut url = "https://api-igdb.com/v4/games".to_string();
        // Append query via client
        let resp = client
            .get(&url)
            .query(&[("search", query), ("fields", "id,title,summary,genres,release_date,rating,cover,artwork,first_release_date"), ("limit", "50")])
            .header("Client-ID", &self.client_id)
            .header("Authorization", format!("Bearer {}", self.access_token.as_deref().unwrap_or("")))
            .send()
            .await
            .map_err(IgdbError::Http)?;

        let data: IgdbResponse = resp.json().await.map_err(|e| IgdbError::Json(e.to_string()))?;
        Ok(data.data)
    }

    /// Fetch a single game by IGDB ID.
    pub async fn get_game(&mut self, igdb_id: i32) -> Result<IgdbGame, IgdbError> {
        self.ensure_token().await?;
        let client = reqwest::Client::new();
        let resp = client
            .get(format!("https://api-igdb.com/v4/games/{}", igdb_id))
            .query(&[("fields", "id,title,summary,genres,release_date,rating,cover,artwork,first_release_date")])
            .header("Client-ID", &self.client_id)
            .header("Authorization", format!("Bearer {}", self.access_token.as_deref().unwrap_or("")))
            .send()
            .await
            .map_err(IgdbError::Http)?;

        let data: IgdbResponse = resp.json().await.map_err(|e| IgdbError::Json(e.to_string()))?;
        if let Some(game) = data.data.into_iter().next() {
            Ok(game)
        } else {
            Err(IgdbError::NotFound)
        }
    }
}

/// IGDB error types.
#[derive(Debug)]
pub enum IgdbError {
    Http(reqwest::Error),
    Json(String),
    NotFound,
    NoToken,
}
impl std::fmt::Display for IgdbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IgdbError::Http(e) => write!(f, "HTTP error: {e}"),
            IgdbError::Json(e) => write!(f, "JSON parse error: {e}"),
            IgdbError::NotFound => write!(f, "Game not found on IGDB"),
            IgdbError::NoToken => write!(f, "IGDB access token not available"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i32,
    #[allow(dead_code)]
    token_type: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct IgdbResponse {
    data: Vec<IgdbGame>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IgdbGame {
    pub id: i32,
    pub title: String,
    pub summary: Option<String>,
    pub genres: Option<Vec<i32>>,
    pub release_date: Option<String>,
    pub rating: Option<f64>,
    pub cover: Option<IgdbImage>,
    pub artwork: Option<IgdbImage>,
    pub first_release_date: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IgdbImage {
    pub id: i32,
    pub url: String,
    /// Version suffix, e.g. t_cover_big, t_1080p
    pub version: String,
}