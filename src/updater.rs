//! Self-update: checks GitHub Releases for a newer Nano build, downloads the
//! Windows executable, verifies it, swaps it in place of the running app and
//! restarts Nano.
//!
//! The work runs on a background thread and the UI polls [`state`], the same
//! way the emulator installer reports progress.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// GitHub repository that publishes Nano releases.
pub const REPO: &str = "ilhaammulia/nano";
/// Release asset that holds the portable Windows program.
pub const WINDOWS_ASSET: &str = "nano-windows-x64.exe";
/// Version compiled into this build.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where an update is in its life cycle.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate { version: String },
    Available { version: String },
    Downloading { version: String, done: u64, total: u64 },
    Verifying { version: String },
    Installing { version: String },
    Restarting { version: String },
    Failed(String),
}

impl UpdateState {
    /// True while work is in progress (the busy bar and spinner should run).
    pub fn is_busy(&self) -> bool {
        !matches!(
            self,
            UpdateState::Idle | UpdateState::UpToDate { .. } | UpdateState::Failed(_)
        )
    }

    /// Short text for the value column of the "Check for updates" row.
    pub fn short_value(&self) -> String {
        match self {
            UpdateState::Idle => "Check now".into(),
            UpdateState::Checking => "Checking...".into(),
            UpdateState::UpToDate { .. } => "Up to date".into(),
            UpdateState::Available { version } => format!("v{version} available"),
            UpdateState::Downloading { done, total, .. } if *total > 0 => {
                format!("Downloading {}%", done.saturating_mul(100) / total)
            }
            UpdateState::Downloading { .. } => "Downloading...".into(),
            UpdateState::Verifying { .. } => "Verifying...".into(),
            UpdateState::Installing { .. } => "Installing...".into(),
            UpdateState::Restarting { .. } => "Restarting...".into(),
            UpdateState::Failed(_) => "Try again".into(),
        }
    }

    /// Headline for the update card in Settings > About.
    pub fn headline(&self) -> String {
        match self {
            UpdateState::Idle => "Keep Nano up to date".into(),
            UpdateState::Checking => "Checking for updates...".into(),
            UpdateState::UpToDate { version } => format!("Nano v{version} is up to date"),
            UpdateState::Available { version } => format!("Nano v{version} is available"),
            UpdateState::Downloading { version, .. } => format!("Downloading Nano v{version}..."),
            UpdateState::Verifying { version } => format!("Verifying Nano v{version}..."),
            UpdateState::Installing { version } => format!("Installing Nano v{version}..."),
            UpdateState::Restarting { version } => format!("Restarting Nano v{version}..."),
            UpdateState::Failed(_) => "Couldn't update Nano".into(),
        }
    }

    /// Explanation under the headline.
    pub fn detail(&self) -> String {
        match self {
            UpdateState::Idle => {
                "Checks GitHub for a newer version, then downloads, installs and restarts Nano.".into()
            }
            UpdateState::Checking => "Looking for the latest release on GitHub.".into(),
            UpdateState::UpToDate { version } => {
                format!("You're running the newest version (v{version}).")
            }
            UpdateState::Available { version } => format!("Nano v{version} is ready to download."),
            UpdateState::Downloading { done, total, .. } if *total > 0 => {
                format!("{} of {} downloaded", mb(*done), mb(*total))
            }
            UpdateState::Downloading { done, .. } => format!("{} downloaded", mb(*done)),
            UpdateState::Verifying { .. } => "Checking the download is complete and intact.".into(),
            UpdateState::Installing { .. } => "Replacing the app with the new version.".into(),
            UpdateState::Restarting { .. } => "Nano will open again in a moment.".into(),
            UpdateState::Failed(e) => e.clone(),
        }
    }

    /// 0.0-1.0 while downloading, when the total size is known.
    pub fn progress(&self) -> Option<f32> {
        match self {
            UpdateState::Downloading { done, total, .. } if *total > 0 => {
                Some((*done as f32 / *total as f32).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

static STATE: OnceLock<Mutex<UpdateState>> = OnceLock::new();

fn cell() -> &'static Mutex<UpdateState> {
    STATE.get_or_init(|| Mutex::new(UpdateState::Idle))
}

/// Current update state, cheap to poll from the UI.
pub fn state() -> UpdateState {
    cell().lock().map(|s| s.clone()).unwrap_or(UpdateState::Idle)
}

fn set_state(next: UpdateState) {
    if let Ok(mut s) = cell().lock() {
        *s = next;
    }
}

/// True while Nano is checking, downloading or installing an update.
pub fn is_busy() -> bool {
    cell().lock().map(|s| s.is_busy()).unwrap_or(false)
}

/// Check for a newer release and, if there is one, download and install it.
/// Returns as soon as the background thread starts. The caller's thread needs
/// a Tokio runtime entered, which the UI thread has.
pub fn start(data_dir: &Path) -> Result<(), String> {
    {
        let mut guard = cell().lock().map_err(|_| "the updater is busy".to_string())?;
        if guard.is_busy() {
            return Err("An update is already under way".into());
        }
        *guard = UpdateState::Checking;
    }
    let handle = match tokio::runtime::Handle::try_current() {
        Ok(h) => h,
        Err(_) => {
            set_state(UpdateState::Failed("The updater could not start".into()));
            return Err("the updater could not start".into());
        }
    };
    let data_dir = data_dir.to_path_buf();
    std::thread::spawn(move || {
        if let Err(e) = handle.block_on(run_update(&data_dir)) {
            set_state(UpdateState::Failed(e));
        }
    });
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

async fn run_update(data_dir: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("Nano/{}", CURRENT_VERSION))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    let api_base = format!("https://api.github.com/repos/{REPO}");
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not find where Nano is installed: {e}"))?;
    let outcome = update_from(&client, &api_base, data_dir, &exe, &spawn_new).await?;
    if outcome == Outcome::Restarted {
        // Give the UI a moment to paint "Restarting..." before this process ends.
        std::thread::sleep(Duration::from_millis(450));
        std::process::exit(0);
    }
    Ok(())
}

/// What an update run ended with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    UpToDate,
    Restarted,
}

/// The whole update flow against a GitHub-compatible API. `launch` starts the
/// new program; keeping it a parameter lets tests run the real download,
/// verify, swap and rollback without starting a process.
async fn update_from(
    client: &reqwest::Client,
    api_base: &str,
    data_dir: &Path,
    exe: &Path,
    launch: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<Outcome, String> {
    set_state(UpdateState::Checking);

    let api = format!("{api_base}/releases/latest");
    let resp = client
        .get(&api)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("No releases have been published yet".into());
    }
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub answered {} ({}). Try again in a few minutes.",
            resp.status().as_u16(),
            resp.status().canonical_reason().unwrap_or("error")
        ));
    }
    let release: Release = resp
        .json()
        .await
        .map_err(|e| format!("Could not read the release info: {e}"))?;
    let version = release_version(&release.tag_name);
    if version.is_empty() {
        return Err("The latest release has no version tag".into());
    }
    if !is_newer(&version, CURRENT_VERSION) {
        set_state(UpdateState::UpToDate {
            version: CURRENT_VERSION.to_string(),
        });
        return Ok(Outcome::UpToDate);
    }
    let asset = pick_asset(&release.assets)
        .ok_or_else(|| format!("Release v{version} has no Windows download yet"))?
        .clone();

    set_state(UpdateState::Available {
        version: version.clone(),
    });
    let updates_dir = data_dir.join("updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("Could not prepare the update folder: {e}"))?;
    let staged = updates_dir.join(format!("nano-{version}.exe"));
    let part = updates_dir.join(format!("nano-{version}.exe.part"));
    let _ = fs::remove_file(&part);

    if let Err(e) = download(client, &asset, &part, &version).await {
        let _ = fs::remove_file(&part);
        return Err(e);
    }

    set_state(UpdateState::Verifying {
        version: version.clone(),
    });
    let checked = verify_download(&part, asset.size, asset.digest.as_deref())
        .and_then(|_| ensure_windows_exe(&part));
    if let Err(e) = checked {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let _ = fs::remove_file(&staged);
    fs::rename(&part, &staged).map_err(|e| format!("Could not stage the update: {e}"))?;

    set_state(UpdateState::Installing {
        version: version.clone(),
    });
    let backup = swap_in(exe, &staged)?;

    set_state(UpdateState::Restarting {
        version: version.clone(),
    });
    if let Err(e) = launch(exe) {
        // Put the old Nano back so the app on disk still works.
        let failed = exe.with_file_name("nano-update-failed.exe");
        let _ = fs::rename(exe, &failed);
        let _ = fs::rename(&backup, exe);
        return Err(e);
    }
    Ok(Outcome::Restarted)
}

async fn download(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    to: &Path,
    version: &str,
) -> Result<(), String> {
    let mut resp = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Download failed: GitHub answered {}",
            resp.status().as_u16()
        ));
    }
    let total = resp.content_length().filter(|n| *n > 0).unwrap_or(asset.size);
    let mut file = fs::File::create(to).map_err(|e| format!("Could not save the update: {e}"))?;
    let mut done = 0u64;
    set_state(UpdateState::Downloading {
        version: version.to_string(),
        done: 0,
        total,
    });
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download failed: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Could not save the update: {e}"))?;
        done += chunk.len() as u64;
        set_state(UpdateState::Downloading {
            version: version.to_string(),
            done,
            total: total.max(done),
        });
    }
    file.flush()
        .map_err(|e| format!("Could not save the update: {e}"))?;
    Ok(())
}

/// Swap the downloaded file in where the running program lives. The running
/// program is renamed aside first (Windows allows renaming a running exe), then
/// the new one takes its place. Returns the backup path.
fn swap_in(exe: &Path, staged: &Path) -> Result<PathBuf, String> {
    let dir = exe
        .parent()
        .ok_or("Nano's folder could not be found")?
        .to_path_buf();
    let file_name = exe
        .file_name()
        .ok_or("Nano's program name could not be found")?
        .to_string_lossy()
        .to_string();
    let backup = dir.join(format!("{file_name}.old"));
    let _ = fs::remove_file(&backup);
    fs::rename(exe, &backup).map_err(|e| {
        format!(
            "Could not replace {}: {e}. Move Nano to a folder you can write to and try again.",
            exe.display()
        )
    })?;
    // A rename works when both files are on the same drive; copying covers the
    // case where the data folder sits on another drive.
    let placed = match fs::rename(staged, exe) {
        Ok(()) => Ok(()),
        Err(rename_err) => fs::copy(staged, exe)
            .map(|_| {
                let _ = fs::remove_file(staged);
            })
            .map_err(|copy_err| format!("{rename_err}; {copy_err}")),
    };
    if let Err(e) = placed {
        let _ = fs::rename(&backup, exe);
        return Err(format!("Could not install the update: {e}"));
    }
    Ok(backup)
}

/// Start the freshly installed Nano from the same folder the old one ran in.
fn spawn_new(exe: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new(exe);
    if let Ok(cwd) = std::env::current_dir() {
        cmd.current_dir(cwd);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Detach from the old process so the old window closing doesn't take the new one with it.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start the new version of Nano: {e}"))
}

/// "v1.2.3" -> "1.2.3".
fn release_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

/// Compare two "1.2.3" style versions. A pre-release ("1.0.0-beta.1") sorts
/// before its release ("1.0.0").
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn core_and_pre(v: &str) -> (Vec<u64>, Option<&str>) {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let v = v.split('+').next().unwrap_or(v);
        let (core, pre) = match v.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (v, None),
        };
        let nums = core
            .split('.')
            .map(|part| {
                let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
                digits.parse::<u64>().unwrap_or(0)
            })
            .collect();
        (nums, pre)
    }

    let (a_nums, a_pre) = core_and_pre(a);
    let (b_nums, b_pre) = core_and_pre(b);
    for i in 0..a_nums.len().max(b_nums.len()) {
        let x = a_nums.get(i).copied().unwrap_or(0);
        let y = b_nums.get(i).copied().unwrap_or(0);
        if x != y {
            return x.cmp(&y);
        }
    }
    match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => {
            let mut xs = x.split('.');
            let mut ys = y.split('.');
            loop {
                match (xs.next(), ys.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(p), Some(q)) => {
                        let ord = match (p.parse::<u64>(), q.parse::<u64>()) {
                            (Ok(pn), Ok(qn)) => pn.cmp(&qn),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => p.cmp(q),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

/// True when `latest` is a newer version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    compare_versions(latest, current) == Ordering::Greater
}

/// Pick the portable Windows program out of a release's assets.
fn pick_asset(assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(WINDOWS_ASSET))
        .or_else(|| {
            assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".exe") && !n.contains("setup") && !n.contains("installer")
            })
        })
}

/// The download must have the expected size and, when GitHub issued a SHA-256
/// digest for the asset, the same hash.
fn verify_download(path: &Path, expected_size: u64, digest: Option<&str>) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("The update file is missing: {e}"))?;
    let len = meta.len();
    if len == 0 {
        return Err("The downloaded update is empty".into());
    }
    if expected_size > 0 && len != expected_size {
        return Err(format!(
            "The download was cut short ({len} of {expected_size} bytes)"
        ));
    }
    if let Some(want) = digest.and_then(|d| d.trim().strip_prefix("sha256:")) {
        let got = sha256_file(path)?;
        if !got.eq_ignore_ascii_case(want.trim()) {
            return Err("The update failed its integrity check".into());
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("Could not read the update: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Could not read the update: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Windows programs start with the letters "MZ". Reject anything else so a
/// stray HTML error page can never overwrite Nano.
fn ensure_windows_exe(path: &Path) -> Result<(), String> {
    let mut head = [0u8; 2];
    let mut file = fs::File::open(path).map_err(|e| format!("Could not read the update: {e}"))?;
    file.read_exact(&mut head)
        .map_err(|_| "The downloaded update is not a Windows program".to_string())?;
    if &head != b"MZ" {
        return Err("The downloaded update is not a Windows program".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nano_updater_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn versions_compare_like_semver() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.9.9", "0.10.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(is_newer("1.0.0", "1.0.0-beta.1"));
        assert!(is_newer("1.0.0-beta.2", "1.0.0-beta.1"));
        assert!(!is_newer("1.0.0-beta.1", "1.0.0"));
        assert!(is_newer("1.0.0-beta", "1.0.0-alpha"));
        assert_eq!(release_version(" v0.3.0 "), "0.3.0");
    }

    #[test]
    fn reads_a_github_release_and_picks_the_windows_program() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "assets": [
                {"name": "nano-windows-x64.zip", "browser_download_url": "https://example.test/nano.zip", "size": 100},
                {"name": "nano-windows-x64.exe", "browser_download_url": "https://example.test/nano.exe", "size": 123, "digest": "sha256:abc"},
                {"name": "nano-windows-x64.exe.sha256", "browser_download_url": "https://example.test/nano.exe.sha256", "size": 64}
            ]
        }"#;
        let release: Release = serde_json::from_str(json).unwrap();
        assert_eq!(release.tag_name, "v0.2.0");
        let asset = pick_asset(&release.assets).unwrap();
        assert_eq!(asset.name, "nano-windows-x64.exe");
        assert_eq!(asset.browser_download_url, "https://example.test/nano.exe");
        assert_eq!(asset.size, 123);
        assert_eq!(asset.digest.as_deref(), Some("sha256:abc"));
    }

    #[test]
    fn asset_picker_ignores_installers_and_other_files() {
        let assets = |names: &[(&str, &str)]| -> Vec<ReleaseAsset> {
            names
                .iter()
                .map(|(name, url)| ReleaseAsset {
                    name: name.to_string(),
                    browser_download_url: url.to_string(),
                    size: 0,
                    digest: None,
                })
                .collect()
        };
        assert!(pick_asset(&assets(&[("nano-windows-x64.zip", "u"), ("checksums.txt", "u")])).is_none());
        assert!(pick_asset(&assets(&[
            ("nano-setup-0.2.0.exe", "setup"),
            ("notes.md", "notes"),
            ("nano-portable.exe", "portable"),
        ]))
        .unwrap()
        .browser_download_url
        .eq("portable"));
    }

    #[test]
    fn verifies_size_digest_and_program_header() {
        let dir = temp_dir("verify");
        let file = dir.join("update.exe");
        let bytes = b"MZ fake windows program";
        fs::write(&file, bytes).unwrap();
        let hash = sha256_file(&file).unwrap();
        let digest = format!("sha256:{hash}");

        assert!(verify_download(&file, bytes.len() as u64, Some(&digest)).is_ok());
        assert!(verify_download(&file, bytes.len() as u64, None).is_ok());
        assert!(verify_download(&file, bytes.len() as u64 + 10, Some(&digest)).is_err());
        assert!(verify_download(&file, bytes.len() as u64, Some("sha256:not-the-hash")).is_err());
        assert!(ensure_windows_exe(&file).is_ok());

        let page = dir.join("error.html");
        fs::write(&page, b"<html>Not found</html>").unwrap();
        assert!(ensure_windows_exe(&page).is_err());

        let empty = dir.join("empty.exe");
        fs::write(&empty, b"").unwrap();
        assert!(verify_download(&empty, 0, None).is_err());
        assert!(ensure_windows_exe(&empty).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn swaps_in_the_new_program_and_keeps_a_backup() {
        let dir = temp_dir("swap");
        let exe = dir.join("nano.exe");
        let staged = dir.join("nano-0.2.0.exe");
        fs::write(&exe, b"old nano").unwrap();
        fs::write(&staged, b"MZ new nano").unwrap();

        let backup = swap_in(&exe, &staged).unwrap();

        assert_eq!(fs::read(&exe).unwrap(), b"MZ new nano");
        assert_eq!(fs::read(&backup).unwrap(), b"old nano");
        assert!(!staged.exists());
        assert_eq!(backup, dir.join("nano.exe.old"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Tiny HTTP server for the update tests. `reply` gets the request path and
    /// the server's own address (so fixtures can point at it) and returns the
    /// response body. Each request gets a fresh connection (`Connection: close`).
    fn serve(
        requests: usize,
        reply: impl Fn(&str, std::net::SocketAddr) -> Option<Vec<u8>> + Send + 'static,
    ) -> String {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((stream, _)) = listener.accept() else { break };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                let path = request_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("")
                    .to_string();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let Some(body) = reply(&path, addr) else { continue };
                let mut out = stream;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = out.write_all(head.as_bytes());
                let _ = out.write_all(&body);
                let _ = out.flush();
            }
        });
        format!("http://{addr}")
    }

    fn test_client() -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent("Nano-Test")
            .build()
            .unwrap()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn release_json(tag: &str, addr: std::net::SocketAddr, bytes: &[u8], digest: &str) -> Vec<u8> {
        let json = serde_json::json!({
            "tag_name": tag,
            "assets": [{
                "name": "nano-windows-x64.exe",
                "browser_download_url": format!("http://{addr}/download/nano-windows-x64.exe"),
                "size": bytes.len(),
                "digest": format!("sha256:{digest}"),
            }]
        });
        serde_json::to_vec(&json).unwrap()
    }

    #[tokio::test]
    async fn installs_a_newer_release_and_launches_it() {
        let dir = temp_dir("e2e_install");
        let data = dir.join("data");
        fs::create_dir_all(&data).unwrap();
        let exe = dir.join("nano.exe");
        fs::write(&exe, b"old nano build").unwrap();

        let new_bytes = b"MZ\x90\x00 this is the new Nano build".to_vec();
        let digest = sha256_hex(&new_bytes);
        let served = new_bytes.clone();
        let base = serve(2, move |path, addr| match path {
            "/repos/test/nano/releases/latest" => {
                Some(release_json("v0.2.0", addr, &served, &digest))
            }
            "/download/nano-windows-x64.exe" => Some(served.clone()),
            _ => None,
        });

        let launched = std::sync::atomic::AtomicBool::new(false);
        let outcome = update_from(
            &test_client(),
            &format!("{base}/repos/test/nano"),
            &data,
            &exe,
            &|path| {
                assert_eq!(path, exe);
                launched.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            },
        )
        .await
        .unwrap();

        assert_eq!(outcome, Outcome::Restarted);
        assert!(launched.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(fs::read(&exe).unwrap(), new_bytes);
        assert_eq!(fs::read(dir.join("nano.exe.old")).unwrap(), b"old nano build");
        // The staged copy was moved into place, not left behind.
        assert!(!data.join("updates").join("nano-0.2.0.exe").exists());
        assert!(!data.join("updates").join("nano-0.2.0.exe.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn does_nothing_when_the_latest_release_is_not_newer() {
        let dir = temp_dir("e2e_current");
        let data = dir.join("data");
        fs::create_dir_all(&data).unwrap();
        let exe = dir.join("nano.exe");
        fs::write(&exe, b"current nano").unwrap();
        let base = serve(1, |path, _| {
            (path == "/repos/test/nano/releases/latest")
                .then(|| serde_json::to_vec(&serde_json::json!({ "tag_name": "v0.0.9", "assets": [] })).unwrap())
        });
        let launched = std::sync::atomic::AtomicBool::new(false);
        let outcome = update_from(
            &test_client(),
            &format!("{base}/repos/test/nano"),
            &data,
            &exe,
            &|_| {
                launched.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(outcome, Outcome::UpToDate);
        assert!(!launched.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(fs::read(&exe).unwrap(), b"current nano");
        assert!(!dir.join("nano.exe.old").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn restores_the_old_program_if_the_new_one_will_not_start() {
        let dir = temp_dir("e2e_rollback");
        let data = dir.join("data");
        fs::create_dir_all(&data).unwrap();
        let exe = dir.join("nano.exe");
        fs::write(&exe, b"old working nano").unwrap();
        let new_bytes = b"MZ\x00 broken new build".to_vec();
        let digest = sha256_hex(&new_bytes);
        let served = new_bytes.clone();
        let base = serve(2, move |path, addr| match path {
            "/repos/test/nano/releases/latest" => {
                Some(release_json("v9.9.9", addr, &served, &digest))
            }
            "/download/nano-windows-x64.exe" => Some(served.clone()),
            _ => None,
        });

        let err = update_from(
            &test_client(),
            &format!("{base}/repos/test/nano"),
            &data,
            &exe,
            &|_| Err("Could not start the new version of Nano: boom".into()),
        )
        .await
        .unwrap_err();
        assert!(err.contains("Could not start"), "{err}");
        // The old Nano is back in place and the broken download is not.
        assert_eq!(fs::read(&exe).unwrap(), b"old working nano");
        assert!(!dir.join("nano.exe.old").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rejects_a_download_that_fails_its_digest_check() {
        let dir = temp_dir("e2e_bad_digest");
        let data = dir.join("data");
        fs::create_dir_all(&data).unwrap();
        let exe = dir.join("nano.exe");
        fs::write(&exe, b"untouched nano").unwrap();
        let served = b"MZ\x00 tampered download".to_vec();
        let base = serve(2, move |path, addr| match path {
            "/repos/test/nano/releases/latest" => Some(release_json(
                "v0.3.0",
                addr,
                &served,
                "0000000000000000000000000000000000000000000000000000000000000000",
            )),
            "/download/nano-windows-x64.exe" => Some(served.clone()),
            _ => None,
        });

        let err = update_from(
            &test_client(),
            &format!("{base}/repos/test/nano"),
            &data,
            &exe,
            &|_| panic!("nothing should be launched"),
        )
        .await
        .unwrap_err();
        assert!(err.contains("integrity"), "{err}");
        assert_eq!(fs::read(&exe).unwrap(), b"untouched nano");
        assert!(!dir.join("nano.exe.old").exists());
        assert!(!data.join("updates").join("nano-0.3.0.exe").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_reports_a_read_only_location_without_losing_the_old_program() {
        let dir = temp_dir("swap_missing");
        let exe = dir.join("not-here").join("nano.exe");
        let staged = dir.join("nano-0.2.0.exe");
        fs::write(&staged, b"MZ new nano").unwrap();
        let err = swap_in(&exe, &staged).unwrap_err();
        assert!(err.contains("Could not replace"), "{err}");
        assert!(staged.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
