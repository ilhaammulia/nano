//! Cloud saves through the self-hosted Nano server (see `server/`).
//!
//! `sync_all` compares every local save with the server and moves the newer side across:
//! the same call runs before a game starts (pull) and after the emulator closes (push).
//! Nothing is ever overwritten without a copy: local saves are backed up to
//! `data/backups/` first, and the server keeps older versions itself.

use crate::domain::save::SaveItem;
use crate::infrastructure::saves_fs as saves;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone)]
pub struct CloudCfg {
    pub url: String,
    pub token: String,
    pub device: String,
}

impl CloudCfg {
    pub fn is_set(&self) -> bool {
        !self.url.trim().is_empty() && !self.token.trim().is_empty()
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Remote {
    key: String,
    hash: String,
    modified: u64,
    #[serde(default)]
    device: String,
    #[serde(default)]
    dir: bool,
}

/// A save that changed both locally and on the server since the last sync.
#[derive(Debug, Clone)]
pub struct SaveConflict {
    pub key: String,
    pub local_path: PathBuf,
    pub is_dir: bool,
    pub local_modified: Option<i64>,
    pub cloud_modified: Option<i64>,
    pub cloud_hash: String,
    pub cloud_device: String,
}

#[derive(Debug, Default)]
pub struct SyncReport {
    pub uploaded: Vec<String>,
    pub downloaded: Vec<String>,
    pub kept_both: Vec<String>,
    pub conflicts: Vec<SaveConflict>,
    pub problems: Vec<String>,
}

impl SyncReport {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.uploaded.is_empty() {
            parts.push(format!("{} uploaded", self.uploaded.len()));
        }
        if !self.downloaded.is_empty() {
            parts.push(format!("{} downloaded", self.downloaded.len()));
        }
        if !self.conflicts.is_empty() {
            parts.push(format!(
                "{} conflict(s) need your choice",
                self.conflicts.len()
            ));
        }
        if !self.kept_both.is_empty() {
            parts.push(format!(
                "{} changed on two devices (newest kept, the other is in backups)",
                self.kept_both.len()
            ));
        }
        let mut text = if parts.is_empty() {
            "Saves are up to date".to_string()
        } else {
            format!("Saves synced: {}", parts.join(", "))
        };
        if let Some(p) = self.problems.first() {
            text.push_str(&format!("  |  {} problem(s): {p}", self.problems.len()));
        }
        text
    }
}

/// What to do with one save.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// Both sides match: just remember it.
    Same,
    Upload,
    Download,
    /// Both changed since the last sync.
    Conflict,
}

/// `local` and `remote` are content hashes, `base` is the hash both sides agreed on last time.
pub fn decide(local: Option<&str>, remote: Option<&str>, base: Option<&str>) -> Act {
    match (local, remote) {
        (None, None) => Act::Nothing,
        (Some(_), None) => Act::Upload,
        (None, Some(_)) => Act::Download,
        (Some(l), Some(r)) if l == r => Act::Same,
        (Some(l), Some(r)) => {
            if base == Some(l) {
                Act::Download
            } else if base == Some(r) {
                Act::Upload
            } else {
                Act::Conflict
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn zip_err(e: zip::result::ZipError) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Other, e.to_string())
}

fn add_dir(zip: &mut ZipWriter<Cursor<Vec<u8>>>, root: &Path, dir: &Path, opts: SimpleFileOptions) -> std::io::Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            add_dir(zip, root, &p, opts)?;
        } else {
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            zip.start_file(rel, opts).map_err(zip_err)?;
            std::io::copy(&mut fs::File::open(&p)?, zip)?;
        }
    }
    Ok(())
}

/// Pack a save into a zip that is byte-identical for identical content, so its hash is a
/// reliable "did this change" signal on every device.
pub fn pack(item: &SaveItem) -> std::io::Result<(Vec<u8>, String)> {
    pack_many(&[item])
}

/// Pack multiple save items (such as all PCSX2 `.ps2` memory cards) into one deterministic zip.
pub fn pack_many(items: &[&SaveItem]) -> std::io::Result<(Vec<u8>, String)> {
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut sorted: Vec<&SaveItem> = items.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    for item in sorted {
        if item.is_dir {
            add_dir(&mut zip, &item.path, &item.path, opts)?;
        } else {
            zip.start_file(item.name.clone(), opts).map_err(zip_err)?;
            std::io::copy(&mut fs::File::open(&item.path)?, &mut zip)?;
        }
    }
    let bytes = zip.finish().map_err(zip_err)?.into_inner();
    let hash = hex(&Sha256::digest(&bytes));
    Ok((bytes, hash))
}

/// Unpack a downloaded save to `dest` (a file or a folder), replacing what is there.
pub fn unpack(bytes: &[u8], dest: &Path, is_dir: bool) -> std::io::Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    if is_dir {
        if dest.exists() {
            fs::remove_dir_all(dest)?;
        }
        fs::create_dir_all(dest)?;
    } else if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(zip_err)?;
        if entry.is_dir() {
            continue;
        }
        // enclosed_name() rejects absolute paths and "..".
        let Some(rel) = entry.enclosed_name() else { continue };
        let out = if is_dir { dest.join(rel) } else { dest.to_path_buf() };
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        // Stream to disk: a save state can be tens of MB.
        std::io::copy(&mut entry, &mut fs::File::create(out)?)?;
    }
    Ok(())
}

fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("sync_state.json")
}

fn load_state(data_dir: &Path) -> HashMap<String, String> {
    fs::read(state_path(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_state(data_dir: &Path, state: &HashMap<String, String>) {
    if let Ok(bytes) = serde_json::to_vec_pretty(state) {
        let _ = fs::write(state_path(data_dir), bytes);
    }
}

/// Accepts "homelab:8787" as well as "http://homelab:8787/".
fn parse_server(text: &str) -> Result<reqwest::Url, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("enter the server address first".into());
    }
    let full = if t.contains("://") { t.to_string() } else { format!("http://{t}") };
    reqwest::Url::parse(&full).map_err(|e| format!("bad server address: {e}"))
}

/// Sign in with a username and password. The server creates the account when the name is
/// new. Returns the device token and whether the account was just created. Blocks.
pub fn login(server: &str, username: &str, password: &str) -> Result<(String, bool), String> {
    let mut url = parse_server(server)?;
    url.path_segments_mut().map_err(|_| "bad server address".to_string())?.pop_if_empty().extend(["v1", "login"]);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(30))
            .user_agent("Nano-Launcher")
            .build()
            .map_err(|e| e.to_string())?;
        let resp = http
            .post(url)
            .json(&serde_json::json!({ "username": username.trim(), "password": password }))
            .send()
            .await
            .map_err(|e| format!("cannot reach the server: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(if text.is_empty() { format!("server answered {status}") } else { text });
        }
        #[derive(Deserialize)]
        struct Out {
            token: String,
            created: bool,
        }
        let out: Out = resp.json().await.map_err(|e| format!("unreadable server answer: {e}"))?;
        Ok((out.token, out.created))
    })
}

struct Api {
    http: reqwest::Client,
    cfg: CloudCfg,
}

impl Api {
    fn url(&self, segments: &[&str]) -> Result<reqwest::Url, String> {
        let mut u = parse_server(&self.cfg.url)?;
        u.path_segments_mut().map_err(|_| "bad server address".to_string())?.pop_if_empty().extend(["v1", "saves"]).extend(segments);
        Ok(u)
    }

    fn auth(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        rb.bearer_auth(self.cfg.token.trim())
    }

    async fn list(&self) -> Result<Vec<Remote>, String> {
        let resp = self.auth(self.http.get(self.url(&[])?)).send().await.map_err(|e| format!("cannot reach the server: {e}"))?;
        match resp.status().as_u16() {
            200 => resp.json().await.map_err(|e| format!("unreadable server answer: {e}")),
            401 => Err("the server rejected the token".into()),
            s => Err(format!("server answered {s}")),
        }
    }

    async fn download(&self, key: &str) -> Result<Vec<u8>, String> {
        let (kind, name) = key.split_once('/').ok_or("bad key")?;
        let resp = self.auth(self.http.get(self.url(&[kind, name])?)).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("download failed ({})", resp.status()));
        }
        resp.bytes().await.map(|b| b.to_vec()).map_err(|e| e.to_string())
    }

    async fn upload(&self, key: &str, bytes: Vec<u8>, hash: &str, base: Option<&str>, dir: bool) -> Result<(), String> {
        let (kind, name) = key.split_once('/').ok_or("bad key")?;
        let mut rb = self
            .auth(self.http.put(self.url(&[kind, name])?))
            .header("X-Nano-Hash", hash)
            .header("X-Nano-Device", self.cfg.device.clone())
            .header("X-Nano-Dir", if dir { "1" } else { "0" })
            .body(bytes);
        if let Some(b) = base {
            rb = rb.header("X-Nano-Base", b);
        }
        let resp = rb.send().await.map_err(|e| e.to_string())?;
        match resp.status().as_u16() {
            200 => Ok(()),
            409 => Err("another device saved at the same moment, try again".into()),
            s => Err(format!("upload failed ({s})")),
        }
    }
}

/// Watch emulator save directories via the OS file watcher (`notify`) and upload changes
/// after a short quiet period (debounce) so mid-write files are never sent half-written.
/// Falls back to periodic `saves::stamp()` polling when no directories exist or watching fails.
/// Stops when `running` is false.
pub fn watch(
    cfg: CloudCfg,
    data_dir: PathBuf,
    running: std::sync::Arc<std::sync::atomic::AtomicBool>,
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    result: std::sync::Arc<std::sync::Mutex<Option<String>>>,
) {
    use notify::{RecursiveMode, Watcher};
    use std::sync::atomic::Ordering::SeqCst;
    use std::sync::mpsc;
    std::thread::spawn(move || {
        let upload_if_idle = || {
            if !busy.swap(true, SeqCst) {
                let text = match sync_all(&cfg, &data_dir, true) {
                    Ok(r) if r.uploaded.is_empty() && r.problems.is_empty() => None,
                    Ok(r) => Some(r.summary()),
                    Err(e) => Some(format!("Cloud sync failed: {e}")),
                };
                busy.store(false, SeqCst);
                if let Some(text) = text {
                    if let Ok(mut slot) = result.lock() {
                        *slot = Some(text);
                    }
                }
            }
        };

        let dirs = saves::watch_dirs();
        let (tx, rx) = mpsc::channel();
        let watcher = if dirs.is_empty() {
            None
        } else {
            notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
                if let Ok(ev) = res {
                    if matches!(
                        ev.kind,
                        notify::EventKind::Create(_)
                            | notify::EventKind::Modify(_)
                            | notify::EventKind::Remove(_)
                    ) {
                        let _ = tx.send(());
                    }
                }
            })
            .ok()
            .and_then(|mut w| {
                let mut watched = 0usize;
                for dir in &dirs {
                    if w.watch(dir, RecursiveMode::Recursive).is_ok() {
                        watched += 1;
                    }
                }
                if watched > 0 { Some(w) } else { None }
            })
        };

        if let Some(_watcher) = watcher {
            let debounce = Duration::from_secs(3);
            let mut dirty = false;
            let mut last_event = std::time::Instant::now();
            while running.load(SeqCst) {
                match rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(()) => {
                        dirty = true;
                        last_event = std::time::Instant::now();
                        while rx.try_recv().is_ok() {
                            last_event = std::time::Instant::now();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if dirty && last_event.elapsed() >= debounce {
                            dirty = false;
                            upload_if_idle();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            return;
        }

        // Fallback: no existing save dirs or OS watcher unavailable.
        let mut synced = saves::stamp();
        let mut seen = synced;
        while running.load(SeqCst) {
            std::thread::sleep(Duration::from_secs(3));
            if !running.load(SeqCst) {
                break;
            }
            let now = saves::stamp();
            if now != synced && now == seen {
                upload_if_idle();
                synced = now;
            }
            seen = now;
        }
    });
}

/// Sync every save once. Blocks, so call it from a background thread.
/// `push_only` is for use while a game runs: it uploads changes but never touches local files.
pub fn sync_all(cfg: &CloudCfg, data_dir: &Path, push_only: bool) -> Result<SyncReport, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(sync_async(cfg, data_dir, push_only))
}

async fn sync_async(cfg: &CloudCfg, data_dir: &Path, push_only: bool) -> Result<SyncReport, String> {
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(180))
        .user_agent("Nano-Launcher")
        .build()
        .map_err(|e| e.to_string())?;
    let api = Api { http, cfg: cfg.clone() };
    let remote: HashMap<String, Remote> = api.list().await?.into_iter().map(|r| (r.key.clone(), r)).collect();
    let local: HashMap<String, SaveItem> =
        saves::items().into_iter().map(|i| (format!("{}/{}", i.kind, i.name), i)).collect();
    let mut state = load_state(data_dir);
    let backups = data_dir.join("backups");
    let mut report = SyncReport::default();

    let keys: BTreeSet<&String> = local.keys().chain(remote.keys()).collect();
    for key in keys {
        let item = local.get(key);
        let packed = match item.map(pack) {
            Some(Ok(p)) => Some(p),
            Some(Err(e)) => {
                report.problems.push(format!("{key}: {e}"));
                continue;
            }
            None => None,
        };
        let l_hash = packed.as_ref().map(|p| p.1.as_str());
        let rem = remote.get(key);
        let r_hash = rem.map(|r| r.hash.as_str());
        let base = state.get(key).map(String::as_str);

        let act = decide(l_hash, r_hash, base);
        // Mid-game: never write into files the emulator has open, and never push over a
        // newer copy from another device. The full sync after the game handles those.
        if push_only && matches!(act, Act::Download | Act::Conflict) {
            continue;
        }
        if act == Act::Conflict {
            if let (Some(local_item), Some(remote_item)) = (item, rem) {
                let local_modified = saves::newest(&local_item.path)
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64);
                report.conflicts.push(SaveConflict {
                    key: key.clone(),
                    local_path: local_item.path.clone(),
                    is_dir: local_item.is_dir,
                    local_modified,
                    cloud_modified: Some(remote_item.modified as i64),
                    cloud_hash: remote_item.hash.clone(),
                    cloud_device: remote_item.device.clone(),
                });
            }
            continue;
        }

        match act {
            Act::Nothing => {}
            Act::Same => {
                if let Some(h) = l_hash {
                    state.insert(key.clone(), h.to_string());
                }
            }
            Act::Upload => {
                let (bytes, hash) = packed.expect("upload needs a local save");
                let is_dir = item.map(|i| i.is_dir).unwrap_or(false);
                match api.upload(key, bytes, &hash, r_hash, is_dir).await {
                    Ok(()) => {
                        state.insert(key.clone(), hash);
                        report.uploaded.push(key.clone());
                    }
                    Err(e) => report.problems.push(format!("{key}: {e}")),
                }
            }
            Act::Download => {
                let rem = rem.expect("download needs a remote save");
                let kind = key.split('/').next().unwrap_or("");
                let name = key.split_once('/').map(|x| x.1).unwrap_or("");
                let dest = match item {
                    Some(i) => Some(i.path.clone()),
                    None => saves::target_dir(kind).map(|d| d.join(name)),
                };
                let Some(dest) = dest else {
                    report.problems.push(format!("{key}: install the emulator first"));
                    continue;
                };
                match api.download(key).await {
                    Ok(bytes) => {
                        if hex(&Sha256::digest(&bytes)) != rem.hash {
                            report.problems.push(format!("{key}: download was damaged"));
                            continue;
                        }
                        if dest.exists() {
                            if let Err(e) = saves::backup(&dest, &backups) {
                                report.problems.push(format!("{key}: backup failed, left unchanged ({e})"));
                                continue;
                            }
                        }
                        match unpack(&bytes, &dest, rem.dir) {
                            Ok(()) => {
                                state.insert(key.clone(), rem.hash.clone());
                                report.downloaded.push(key.clone());
                            }
                            Err(e) => report.problems.push(format!("{key}: {e}")),
                        }
                    }
                    Err(e) => report.problems.push(format!("{key}: {e}")),
                }
            }
            Act::Conflict => unreachable!(),
        }
    }
    save_state(data_dir, &state);
    Ok(report)
}

/// Apply the user's choice for a conflicted save (`use_local = true` uploads local over cloud;
/// `false` backs up local and downloads cloud).
pub fn resolve_conflict(
    cfg: &CloudCfg,
    data_dir: &Path,
    conflict: &SaveConflict,
    use_local: bool,
) -> Result<String, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(resolve_conflict_async(cfg, data_dir, conflict, use_local))
}

async fn resolve_conflict_async(
    cfg: &CloudCfg,
    data_dir: &Path,
    conflict: &SaveConflict,
    use_local: bool,
) -> Result<String, String> {
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(180))
        .user_agent("Nano-Launcher")
        .build()
        .map_err(|e| e.to_string())?;
    let api = Api {
        http,
        cfg: cfg.clone(),
    };
    let mut state = load_state(data_dir);
    let backups = data_dir.join("backups");

    if use_local {
        let item = SaveItem {
            kind: "",
            name: String::new(),
            path: conflict.local_path.clone(),
            is_dir: conflict.is_dir,
            game_id: None,
        };
        let (bytes, hash) = pack(&item).map_err(|e| e.to_string())?;
        api.upload(
            &conflict.key,
            bytes,
            &hash,
            Some(&conflict.cloud_hash),
            conflict.is_dir,
        )
        .await?;
        state.insert(conflict.key.clone(), hash);
        save_state(data_dir, &state);
        Ok(format!(
            "Conflict resolved: kept local save for {}",
            conflict.key
        ))
    } else {
        let bytes = api.download(&conflict.key).await?;
        if hex(&Sha256::digest(&bytes)) != conflict.cloud_hash {
            return Err(format!("{}: download was damaged", conflict.key));
        }
        if conflict.local_path.exists() {
            saves::backup(&conflict.local_path, &backups)
                .map_err(|e| format!("{}: backup failed, left unchanged ({e})", conflict.key))?;
        }
        unpack(&bytes, &conflict.local_path, conflict.is_dir).map_err(|e| e.to_string())?;
        state.insert(conflict.key.clone(), conflict.cloud_hash.clone());
        save_state(data_dir, &state);
        Ok(format!(
            "Conflict resolved: used cloud save for {} (local copy backed up)",
            conflict.key
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions() {
        assert_eq!(decide(None, None, None), Act::Nothing);
        assert_eq!(decide(Some("a"), None, None), Act::Upload);
        assert_eq!(decide(None, Some("a"), None), Act::Download);
        assert_eq!(decide(Some("a"), Some("a"), None), Act::Same);
        // only the server changed
        assert_eq!(decide(Some("a"), Some("b"), Some("a")), Act::Download);
        // only this device changed
        assert_eq!(decide(Some("b"), Some("a"), Some("a")), Act::Upload);
        // both changed
        assert_eq!(decide(Some("b"), Some("c"), Some("a")), Act::Conflict);
        // never synced and different: do not guess
        assert_eq!(decide(Some("b"), Some("c"), None), Act::Conflict);
    }

    #[test]
    fn packing_is_repeatable_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!("nano-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.bin"), b"one").unwrap();
        fs::write(dir.join("sub/b.bin"), b"two").unwrap();
        let item = SaveItem { kind: "psp-saves", name: "GAME".into(), path: dir.clone(), is_dir: true, game_id: None };
        let (bytes, h1) = pack(&item).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        let (_, h2) = pack(&item).unwrap();
        assert_eq!(h1, h2, "same content must give the same hash");
        let out = dir.with_extension("out");
        let _ = fs::remove_dir_all(&out);
        unpack(&bytes, &out, true).unwrap();
        assert_eq!(fs::read(out.join("sub/b.bin")).unwrap(), b"two");
        fs::write(dir.join("a.bin"), b"changed").unwrap();
        assert_ne!(pack(&item).unwrap().1, h1);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&out);
    }

    /// End-to-end against a running server: `NANO_TEST_URL=http://127.0.0.1:8799 cargo test e2e -- --ignored` (server with a fresh NANO_DATA)
    #[test]
    #[ignore]
    fn e2e_two_devices() {
        let url = std::env::var("NANO_TEST_URL").unwrap();
        // Sign in from the client side: the account is created on first use.
        let (token, created) = login(&url, "e2e-user", "e2e-password-1").unwrap();
        assert!(created || !token.is_empty());
        assert!(login(&url, "e2e-user", "wrong-password").is_err());
        let root = std::env::temp_dir().join(format!("nano-e2e-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (home_a, home_b) = (root.join("homeA"), root.join("homeB"));
        let (data_a, data_b) = (root.join("dataA"), root.join("dataB"));
        for d in [&data_a, &data_b] {
            fs::create_dir_all(d).unwrap();
        }
        fs::create_dir_all(home_a.join("Documents/PCSX2/memcards")).unwrap();
        fs::create_dir_all(home_b.join("Documents/PCSX2/memcards")).unwrap();
        fs::create_dir_all(home_a.join("Documents/PPSSPP/PSP/SAVEDATA/ULUS10041")).unwrap();
        fs::write(home_a.join("Documents/PCSX2/memcards/Mcd001.ps2"), b"card v1").unwrap();
        fs::write(home_a.join("Documents/PPSSPP/PSP/SAVEDATA/ULUS10041/DATA.BIN"), b"psp save").unwrap();
        let cfg = CloudCfg { url, token, device: "test".into() };

        std::env::set_var("USERPROFILE", &home_a);
        let r = sync_all(&cfg, &data_a, false).unwrap();
        assert_eq!(r.uploaded.len(), 2, "{r:?}");
        assert!(r.problems.is_empty(), "{r:?}");
        // second run: nothing to do
        let r = sync_all(&cfg, &data_a, false).unwrap();
        assert!(r.uploaded.is_empty() && r.downloaded.is_empty(), "{r:?}");

        // device B has no PPSSPP folder yet and no emulator: card downloads, psp save reports a problem
        std::env::set_var("USERPROFILE", &home_b);
        let r = sync_all(&cfg, &data_b, false).unwrap();
        assert_eq!(r.downloaded, vec!["ps2-memcards/Mcd001.ps2".to_string()], "{r:?}");
        assert_eq!(fs::read(home_b.join("Documents/PCSX2/memcards/Mcd001.ps2")).unwrap(), b"card v1");

        // B plays and saves, then A pulls it and the old A copy is backed up
        fs::write(home_b.join("Documents/PCSX2/memcards/Mcd001.ps2"), b"card v2 from B").unwrap();
        let r = sync_all(&cfg, &data_b, false).unwrap();
        assert_eq!(r.uploaded.len(), 1, "{r:?}");
        std::env::set_var("USERPROFILE", &home_a);
        let r = sync_all(&cfg, &data_a, false).unwrap();
        assert_eq!(r.downloaded.len(), 1, "{r:?}");
        assert_eq!(fs::read(home_a.join("Documents/PCSX2/memcards/Mcd001.ps2")).unwrap(), b"card v2 from B");
        assert!(data_a.join("backups").is_dir());
        let _ = fs::remove_dir_all(&root);
    }

    /// Watcher end-to-end: `NANO_TEST_URL=127.0.0.1:PORT cargo test e2e_watch -- --ignored` (fresh server).
    #[test]
    #[ignore]
    fn e2e_watch_uploads_on_save() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};
        let url = std::env::var("NANO_TEST_URL").unwrap();
        let (token, _) = login(&url, "watch-user", "watch-password-1").unwrap();
        let root = std::env::temp_dir().join(format!("nano-watch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let card = home.join("Documents/PCSX2/memcards/Mcd001.ps2");
        fs::create_dir_all(card.parent().unwrap()).unwrap();
        fs::write(&card, b"before").unwrap();
        std::env::set_var("USERPROFILE", &home);
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        let cfg = CloudCfg { url: url.clone(), token, device: "w".into() };
        sync_all(&cfg, &data, false).unwrap();

        let running = Arc::new(AtomicBool::new(true));
        let busy = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        watch(cfg.clone(), data.clone(), running.clone(), busy, result.clone());
        std::thread::sleep(Duration::from_secs(1));
        // "Save in the emulator" while the game is running.
        fs::write(&card, b"saved mid game").unwrap();
        std::thread::sleep(Duration::from_secs(10));
        running.store(false, Ordering::SeqCst);
        let msg = result.lock().unwrap().clone().unwrap_or_default();
        assert!(msg.contains("1 uploaded"), "watcher said: {msg:?}");

        // a second device sees the mid-game save
        let home2 = root.join("home2");
        fs::create_dir_all(home2.join("Documents/PCSX2/memcards")).unwrap();
        std::env::set_var("USERPROFILE", &home2);
        let data2 = root.join("data2");
        fs::create_dir_all(&data2).unwrap();
        let r = sync_all(&cfg, &data2, false).unwrap();
        assert_eq!(r.downloaded.len(), 1, "{r:?}");
        assert_eq!(fs::read(home2.join("Documents/PCSX2/memcards/Mcd001.ps2")).unwrap(), b"saved mid game");
        let _ = fs::remove_dir_all(&root);
    }
}
