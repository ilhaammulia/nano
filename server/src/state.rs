//! Shared application state, in-memory account cache, and atomic file helpers.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

/// Older versions kept per save, so a bad upload can always be rolled back by hand.
pub const KEEP_VERSIONS: usize = 5;
pub const MAX_BODY: usize = 1024 * 1024 * 1024;
pub const MAX_TOKENS_PER_USER: usize = 20;

#[derive(Clone)]
pub struct App {
    pub root: Arc<PathBuf>,
    pub signup: bool,
    /// In-memory cache of `accounts.json` so authenticated requests never re-read disk.
    pub accounts: Arc<RwLock<BTreeMap<String, Account>>>,
    /// Serializes writes so two devices cannot interleave on one save or account update.
    pub write_lock: Arc<Mutex<()>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Meta {
    pub key: String,
    pub hash: String,
    pub size: u64,
    pub modified: u64,
    pub device: String,
    pub dir: bool,
}

/// One account: an argon2 password hash and the sha256 hashes of its device tokens.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Account {
    pub password: String,
    #[serde(default)]
    pub tokens: Vec<String>,
}

impl App {
    pub fn load(root: PathBuf, signup: bool) -> Self {
        let accounts = read_accounts(&root);
        Self {
            root: Arc::new(root),
            signup,
            accounts: Arc::new(RwLock::new(accounts)),
            write_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn folder(&self, user: &str, kind: &str) -> PathBuf {
        self.root.join("users").join(user).join("saves").join(kind)
    }

    pub fn blob(&self, user: &str, kind: &str, name: &str) -> PathBuf {
        self.folder(user, kind).join(format!("{name}.zip"))
    }

    pub fn meta_path(&self, user: &str, kind: &str, name: &str) -> PathBuf {
        self.folder(user, kind).join(format!("{name}.json"))
    }

    pub fn read_meta(&self, user: &str, kind: &str, name: &str) -> Option<Meta> {
        serde_json::from_slice(&fs::read(self.meta_path(user, kind, name)).ok()?).ok()
    }

    /// Look up the account owning this bearer token from the in-memory cache.
    pub fn who(&self, token: &str) -> Option<String> {
        let digest = sha(token);
        let guard = self.accounts.read().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .find(|(_, a)| a.tokens.contains(&digest))
            .map(|(name, _)| name.clone())
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Kinds and names become folder and file names, so keep them plain.
pub fn valid(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 200
        && part != "."
        && part != ".."
        && !part
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn sha(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

pub fn accounts_file(root: &Path) -> PathBuf {
    root.join("accounts.json")
}

pub fn read_accounts(root: &Path) -> BTreeMap<String, Account> {
    fs::read(accounts_file(root))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn write_accounts(root: &Path, accounts: &BTreeMap<String, Account>) -> io::Result<()> {
    write_json_atomic(&accounts_file(root), accounts)
}

/// Write JSON via a sibling `.tmp` file and rename so crashes never truncate data.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp_path = PathBuf::from(tmp);
    fs::write(&tmp_path, bytes)?;
    fs::rename(tmp_path, path)
}
