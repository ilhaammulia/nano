//! One-click emulator installer: downloads the latest official Windows build
//! (PCSX2, PPSSPP), unpacks it into `data/emulators/<id>/` and reports progress.
//!
//! Installs run on a background thread. The UI polls [`state`] every frame, so no
//! callbacks are needed.

use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Where an emulator is in its install life cycle.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallState {
    NotInstalled,
    Downloading { done: u64, total: u64 },
    Extracting,
    Installed,
    Failed(String),
}

impl InstallState {
    /// Short human text for the UI.
    pub fn label(&self) -> String {
        match self {
            InstallState::NotInstalled => "Not installed".into(),
            InstallState::Downloading { done, total } if *total > 0 => {
                format!("Downloading {}%  ({} / {} MB)", done * 100 / total, done / 1_048_576, total / 1_048_576)
            }
            InstallState::Downloading { done, .. } => format!("Downloading {} MB", done / 1_048_576),
            InstallState::Extracting => "Unpacking...".into(),
            InstallState::Installed => "Installed".into(),
            InstallState::Failed(e) => format!("Failed: {e}"),
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, InstallState::Downloading { .. } | InstallState::Extracting)
    }
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static STATES: OnceLock<Mutex<HashMap<String, InstallState>>> = OnceLock::new();

fn states() -> &'static Mutex<HashMap<String, InstallState>> {
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_state(id: &str, st: InstallState) {
    if !st.is_busy() {
        forget_exe(id);
    }
    if let Ok(mut map) = states().lock() {
        map.insert(id.to_string(), st);
    }
}

/// Folder that holds installed emulators (`data/emulators`). Call once at start-up.
pub fn set_root(path: PathBuf) {
    let _ = ROOT.set(path);
}

fn root() -> Option<&'static PathBuf> {
    ROOT.get()
}

/// Static facts about one emulator build for the current computer.
struct Source {
    /// Path of the program inside the install folder, e.g. `pcsx2-qt.exe` or
    /// `PCSX2.app/Contents/MacOS/PCSX2`. Matched against the end of each file path.
    /// One `*` in a plain file name stands for a version number.
    exe: &'static str,
    repo: &'static str,
    /// Picks the right release asset (or URL for non-GitHub APIs).
    pick: fn(&str) -> bool,
    /// Fallback URL when the GitHub lookup fails.
    fallback: Option<&'static str>,
    /// Single-file download (AppImage): saved under this name, not unpacked.
    raw_name: Option<&'static str>,
    /// Custom JSON release endpoint when the emulator doesn't use GitHub Releases.
    api: Option<&'static str>,
}

fn platform_name() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The right download for this computer, or `None` when the emulator has no build for it.
fn source(id: &str) -> Option<Source> {
    let x64 = std::env::consts::ARCH == "x86_64";
    let arm = std::env::consts::ARCH == "aarch64";
    match (id, std::env::consts::OS) {
        ("pcsx2", "windows") if x64 => Some(Source {
            exe: "pcsx2-qt.exe",
            repo: "PCSX2/pcsx2",
            pick: |n| n.contains("windows-x64-Qt.7z") && !n.contains("symbols"),
            fallback: None,
            raw_name: None,
            api: None,
        }),
        ("pcsx2", "macos") => Some(Source {
            exe: ".app/Contents/MacOS/PCSX2",
            repo: "PCSX2/pcsx2",
            pick: |n| n.contains("macos-Qt.tar.xz"),
            fallback: None,
            raw_name: None,
            api: None,
        }),
        ("pcsx2", "linux") if x64 => Some(Source {
            exe: "pcsx2.AppImage",
            repo: "PCSX2/pcsx2",
            pick: |n| n.ends_with("linux-appimage-x64-Qt.AppImage"),
            fallback: None,
            raw_name: Some("pcsx2.AppImage"),
            api: None,
        }),
        ("ppsspp", "windows") if x64 => Some(Source {
            exe: "PPSSPPWindows64.exe",
            repo: "hrydgard/ppsspp",
            pick: |n| n.ends_with("Windows-x64.zip"),
            fallback: Some("https://www.ppsspp.org/files/2_0/ppsspp_win.zip"),
            raw_name: None,
            api: None,
        }),
        ("ppsspp", "windows") if arm => Some(Source {
            exe: "PPSSPPWindowsARM64.exe",
            repo: "hrydgard/ppsspp",
            pick: |n| n.ends_with("Windows-ARM64.zip"),
            fallback: None,
            raw_name: None,
            api: None,
        }),
        ("ppsspp", "macos") => Some(Source {
            exe: ".app/Contents/MacOS/PPSSPPSDL",
            repo: "hrydgard/ppsspp",
            pick: |n| n.contains("macOS") && n.ends_with(".zip"),
            fallback: None,
            raw_name: None,
            api: None,
        }),
        ("ppsspp", "linux") if x64 || arm => Some(Source {
            exe: "ppsspp.AppImage",
            repo: "hrydgard/ppsspp",
            pick: if x64 {
                |n| n.ends_with("anylinux-x86_64.AppImage")
            } else {
                |n| n.ends_with("anylinux-aarch64.AppImage")
            },
            fallback: None,
            raw_name: Some("ppsspp.AppImage"),
            api: None,
        }),
        ("azahar", "windows") if x64 => Some(Source {
            exe: "azahar.exe",
            repo: "azahar-emu/azahar",
            pick: |n| n.contains("windows-msvc") && n.ends_with(".zip"),
            fallback: None,
            raw_name: None,
            api: None,
        }),
        ("azahar", "macos") => Some(Source {
            exe: ".app/Contents/MacOS/azahar",
            repo: "azahar-emu/azahar",
            pick: |n| n.contains("macos-universal") && n.ends_with(".zip"),
            fallback: None,
            raw_name: None,
            api: None,
        }),
        ("azahar", "linux") if x64 => Some(Source {
            exe: "azahar.AppImage",
            repo: "azahar-emu/azahar",
            pick: |n| n == "azahar.AppImage",
            fallback: None,
            raw_name: Some("azahar.AppImage"),
            api: None,
        }),
        ("duckstation", "windows") if x64 => Some(Source {
            exe: "duckstation-qt-x64-ReleaseLTCG.exe",
            repo: "stenzek/duckstation",
            pick: |n| n == "duckstation-windows-x64-release.zip",
            fallback: Some("https://github.com/stenzek/duckstation/releases/download/latest/duckstation-windows-x64-release.zip"),
            raw_name: None,
            api: None,
        }),
        ("duckstation", "windows") if arm => Some(Source {
            exe: "duckstation-qt-arm64-ReleaseLTCG.exe",
            repo: "stenzek/duckstation",
            pick: |n| n == "duckstation-windows-arm64-release.zip",
            fallback: Some("https://github.com/stenzek/duckstation/releases/download/latest/duckstation-windows-arm64-release.zip"),
            raw_name: None,
            api: None,
        }),
        ("duckstation", "macos") => Some(Source {
            exe: ".app/Contents/MacOS/DuckStation",
            repo: "stenzek/duckstation",
            pick: |n| n == "duckstation-mac-release.zip",
            fallback: Some("https://github.com/stenzek/duckstation/releases/download/latest/duckstation-mac-release.zip"),
            raw_name: None,
            api: None,
        }),
        ("duckstation", "linux") if x64 => Some(Source {
            exe: "duckstation.AppImage",
            repo: "stenzek/duckstation",
            pick: |n| n == "DuckStation-x64.AppImage",
            fallback: Some("https://github.com/stenzek/duckstation/releases/download/latest/DuckStation-x64.AppImage"),
            raw_name: Some("duckstation.AppImage"),
            api: None,
        }),
        ("duckstation", "linux") if arm => Some(Source {
            exe: "duckstation.AppImage",
            repo: "stenzek/duckstation",
            pick: |n| n == "DuckStation-arm64.AppImage",
            fallback: Some("https://github.com/stenzek/duckstation/releases/download/latest/DuckStation-arm64.AppImage"),
            raw_name: Some("duckstation.AppImage"),
            api: None,
        }),
        ("dolphin", "windows") if x64 => Some(Source {
            exe: "Dolphin.exe",
            repo: "",
            pick: |n| n.ends_with("-x64.7z"),
            fallback: None,
            raw_name: None,
            api: Some("https://dolphin-emu.org/update/latest/beta/"),
        }),
        ("dolphin", "windows") if arm => Some(Source {
            exe: "Dolphin.exe",
            repo: "",
            pick: |n| n.ends_with("-arm64.7z"),
            fallback: None,
            raw_name: None,
            api: Some("https://dolphin-emu.org/update/latest/beta/"),
        }),
        ("dolphin", "linux") if x64 => Some(Source {
            exe: "dolphin.AppImage",
            repo: "",
            pick: |n| n.ends_with("-x64.AppImage"),
            fallback: None,
            raw_name: Some("dolphin.AppImage"),
            api: Some("https://dolphin-emu.org/update/latest/beta/"),
        }),
        ("dolphin", "linux") if arm => Some(Source {
            exe: "dolphin.AppImage",
            repo: "",
            pick: |n| n.ends_with("-arm64.AppImage"),
            fallback: None,
            raw_name: Some("dolphin.AppImage"),
            api: Some("https://dolphin-emu.org/update/latest/beta/"),
        }),
        // Windows only: the Linux build has no window of its own.
        ("tinydroid", "windows") if x64 => Some(Source {
            exe: TINYDROID_EXE,
            repo: "zhinea/tinydroid",
            pick: is_tinydroid_zip,
            fallback: None,
            raw_name: None,
            api: None,
        }),
        _ => None,
    }
}

/// The version is part of the program name (`tinydroid-v0.11.4.exe`).
const TINYDROID_EXE: &str = "tinydroid*.exe";

/// The full Windows package. The `-check.zip` next to it holds only test files.
fn is_tinydroid_zip(name: &str) -> bool {
    name.starts_with("tinydroid-v") && name.ends_with(".zip") && !name.contains("check")
}

/// Where Android apps keep their data (`data/android`), as an absolute path.
pub fn android_data_dir() -> PathBuf {
    let dir = root()
        .and_then(|r| r.parent())
        .unwrap_or(Path::new("data"))
        .join("android");
    std::path::absolute(&dir).unwrap_or(dir)
}

/// Program name to try when nothing is installed (found through PATH).
pub fn default_exe_name(id: &str) -> String {
    match (id, std::env::consts::OS) {
        ("pcsx2", "windows") => "pcsx2-qt.exe",
        ("pcsx2", _) => "pcsx2-qt",
        ("ppsspp", "windows") => "PPSSPPWindows64.exe",
        ("ppsspp", _) => "PPSSPPSDL",
        ("azahar", "windows") => "azahar.exe",
        ("azahar", _) => "azahar",
        ("duckstation", "windows") => "duckstation-qt-x64-ReleaseLTCG.exe",
        ("duckstation", _) => "duckstation-qt",
        ("dolphin", "windows") => "Dolphin.exe",
        ("dolphin", _) => "dolphin-emu",
        ("tinydroid", "windows") => "tinydroid.exe",
        ("tinydroid", _) => "tinydroid",
        _ => "",
    }
    .to_string()
}

/// True when this emulator can be installed on the current computer.
pub fn is_supported(id: &str) -> bool {
    source(id).is_some()
}

/// How long a found (or missing) exe path is trusted before the folder is searched again.
/// Installing or removing an emulator through Nano drops the entry at once; the timeout
/// only covers files changed outside Nano.
const EXE_CACHE_TTL: Duration = Duration::from_secs(5);

type ExeCache = HashMap<String, (Instant, Option<PathBuf>)>;

fn exe_cache() -> &'static Mutex<ExeCache> {
    static CACHE: OnceLock<Mutex<ExeCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn forget_exe(id: &str) {
    if let Ok(mut map) = exe_cache().lock() {
        map.remove(id);
    }
}

/// Path to the installed exe, if the emulator is installed. Screens ask for this on every
/// frame, and an emulator folder can hold thousands of files, so the answer is cached.
pub fn installed_exe(id: &str) -> Option<PathBuf> {
    let exe = source(id)?.exe;
    let dir = root()?.join(id);
    if let Ok(map) = exe_cache().lock() {
        if let Some((at, hit)) = map.get(id) {
            if at.elapsed() < EXE_CACHE_TTL {
                return hit.clone();
            }
        }
    }
    let found = find_file(&dir, exe, 0);
    if let Ok(mut map) = exe_cache().lock() {
        map.insert(id.to_string(), (Instant::now(), found.clone()));
    }
    found
}

/// True while any emulator is downloading or unpacking. Reads memory only, never the disk.
pub fn any_busy() -> bool {
    states()
        .lock()
        .map(|map| map.values().any(InstallState::is_busy))
        .unwrap_or(false)
}

fn find_file(dir: &Path, suffix: &str, depth: usize) -> Option<PathBuf> {
    if depth > 5 {
        return None;
    }
    let suffix = suffix.to_ascii_lowercase();
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_file(&p, &suffix, depth + 1) {
                return Some(found);
            }
        } else {
            let full = p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
            let matches = if suffix.contains('/') || suffix.starts_with('.') {
                full.ends_with(&suffix)
            } else if let Some((start, end)) = suffix.split_once('*') {
                let name = full.rsplit('/').next().unwrap_or(&full);
                name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
            } else {
                full.ends_with(&format!("/{suffix}"))
            };
            if matches {
                return Some(p);
            }
        }
    }
    None
}

/// Current state of an emulator install.
pub fn state(id: &str) -> InstallState {
    if let Some(st) = states().lock().ok().and_then(|m| m.get(id).cloned()) {
        if st.is_busy() || matches!(st, InstallState::Failed(_)) {
            return st;
        }
    }
    if installed_exe(id).is_some() {
        InstallState::Installed
    } else {
        InstallState::NotInstalled
    }
}

/// Start installing `id` in the background. Must be called from a thread where a Tokio
/// runtime is entered (the UI thread is).
pub fn install(id: &str) -> Result<(), String> {
    let src = source(id).ok_or_else(|| {
        let name = super::registry::EMULATORS.iter().find(|e| e.id == id).map_or(id, |e| e.name);
        format!("No {name} build is available for {}", platform_name())
    })?;
    let root = root().ok_or("Install folder is not ready")?.clone();
    if state(id).is_busy() {
        return Ok(());
    }
    let handle = tokio::runtime::Handle::try_current().map_err(|_| "No async runtime".to_string())?;
    set_state(id, InstallState::Downloading { done: 0, total: 0 });
    let id = id.to_string();
    std::thread::spawn(move || {
        let result = handle.block_on(run_install(&id, &src, &root));
        match result {
            Ok(()) => set_state(&id, InstallState::Installed),
            Err(e) => set_state(&id, InstallState::Failed(e)),
        }
    });
    Ok(())
}

/// Delete an installed emulator.
pub fn remove(id: &str) -> Result<(), String> {
    let root = root().ok_or("Install folder is not ready")?;
    if state(id).is_busy() {
        return Err("Wait for the install to finish".into());
    }
    let dir = root.join(id);
    if dir.exists() {
        let removed = fs::remove_dir_all(&dir);
        // Even a half-finished removal may have deleted the exe.
        forget_exe(id);
        removed.map_err(|e| e.to_string())?;
    }
    forget_exe(id);
    if let Ok(mut map) = states().lock() {
        map.remove(id);
    }
    Ok(())
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

async fn run_install(id: &str, src: &Source, root: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent("Nano-Launcher")
        .build()
        .map_err(|e| e.to_string())?;

    let url = match latest_asset(&client, src).await {
        Ok(url) => url,
        Err(e) => match src.fallback {
            Some(url) => url.to_string(),
            None => return Err(e),
        },
    };

    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let dest = root.join(id);
    let staging = root.join(format!("{id}-staging"));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    if let Some(name) = src.raw_name {
        // AppImage: one file, just download it and mark it runnable.
        let file = staging.join(name);
        if let Err(e) = download(&client, &url, &file, id).await {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        make_executable(&file);
    } else {
        let lower = url.to_ascii_lowercase();
        let ext = if lower.ends_with(".7z") {
            "7z"
        } else if lower.ends_with(".tar.xz") {
            "tar.xz"
        } else {
            "zip"
        };
        let archive = root.join(format!("{id}-download.{ext}"));
        download(&client, &url, &archive, id).await?;

        set_state(id, InstallState::Extracting);
        let archive_clone = archive.clone();
        let staging_clone = staging.clone();
        let unpack = tokio::task::spawn_blocking(move || extract(&archive_clone, &staging_clone))
            .await
            .map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&archive);
        if let Err(e) = unpack {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    }

    let exe = find_file(&staging, src.exe, 0).ok_or_else(|| {
        let _ = fs::remove_dir_all(&staging);
        format!("{} not found in the download", src.exe)
    })?;
    make_executable(&exe);
    // Portable mode keeps settings next to the exe instead of in Documents (Windows).
    if matches!(id, "pcsx2" | "duckstation" | "dolphin") && cfg!(windows) {
        if let Some(dir) = exe.parent() {
            let _ = fs::write(dir.join("portable.txt"), b"");
        }
    }

    let _ = fs::remove_dir_all(&dest);
    fs::rename(&staging, &dest).map_err(|e| e.to_string())?;
    Ok(())
}

/// chmod +x on macOS and Linux (downloads lose the executable bit).
fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[derive(Deserialize)]
struct DolphinRelease {
    artifacts: Vec<DolphinArtifact>,
}

#[derive(Deserialize)]
struct DolphinArtifact {
    url: String,
}

async fn latest_asset(client: &reqwest::Client, src: &Source) -> Result<String, String> {
    if let Some(api) = src.api {
        let release: DolphinRelease = client
            .get(api)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("could not look up the latest version: {e}"))?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        return release
            .artifacts
            .into_iter()
            .find(|a| {
                let name = a.url.rsplit('/').next().unwrap_or(&a.url);
                (src.pick)(name)
            })
            .map(|a| a.url)
            .ok_or_else(|| format!("no download found for {} in the latest release", platform_name()));
    }
    let api = format!("https://api.github.com/repos/{}/releases/latest", src.repo);
    let release: Release = client
        .get(api)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("could not look up the latest version: {e}"))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    release
        .assets
        .into_iter()
        .find(|a| (src.pick)(&a.name))
        .map(|a| a.browser_download_url)
        .ok_or_else(|| format!("no download found for {} in the latest release", platform_name()))
}

async fn download(client: &reqwest::Client, url: &str, to: &Path, id: &str) -> Result<(), String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("download failed: {e}"))?;
    let total = resp.content_length().unwrap_or(0);
    let mut file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut done = 0u64;
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("download failed: {e}"))? {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        set_state(id, InstallState::Downloading { done, total });
    }
    file.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    let name = archive.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".7z") {
        return sevenz_rust::decompress_file(archive, dest).map_err(|e| format!("unpack failed: {e}"));
    }
    if name.ends_with(".tar.xz") {
        // tar ships with macOS and Linux and understands .xz.
        return run_tool("tar", &["-xf", &archive.to_string_lossy(), "-C", &dest.to_string_lossy()]);
    }
    if cfg!(target_os = "macos") {
        // ditto keeps the symlinks and permissions inside .app bundles intact.
        return run_tool("ditto", &["-x", "-k", &archive.to_string_lossy(), &dest.to_string_lossy()]);
    }
    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("unpack failed: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        // enclosed_name rejects paths that try to escape the folder.
        let Some(rel) = entry.enclosed_name() else { continue };
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut f = fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn run_tool(tool: &str, args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| format!("could not run {tool}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("unpack failed: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_exactly_one_known_asset_for_this_computer() {
        let pcsx2_assets = [
            "pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage",
            "pcsx2-v2.8.2-linux-flatpak-x64-Qt.flatpak",
            "pcsx2-v2.8.2-macos-Qt.tar.xz",
            "pcsx2-v2.8.2-windows-x64-installer.exe",
            "pcsx2-v2.8.2-windows-x64-Qt-symbols.7z",
            "pcsx2-v2.8.2-windows-x64-Qt.7z",
        ];
        if let Some(src) = source("pcsx2") {
            let n = pcsx2_assets.iter().filter(|a| (src.pick)(a)).count();
            assert_eq!(n, 1);
        }
        let ppsspp_assets = [
            "PPSSPP-v2.0-anylinux-aarch64.AppImage",
            "PPSSPP-v2.0-anylinux-aarch64.AppImage.zsync",
            "PPSSPP-v2.0-anylinux-x86_64.AppImage",
            "PPSSPP-v2.0-anylinux-x86_64.AppImage.zsync",
            "PPSSPP-v2.0-Windows-ARM64.zip",
            "PPSSPP-v2.0-Windows-x64.zip",
            "PPSSPPSDL-macOS-v2.0.zip",
            "PPSSPP-iOS-v2.0.ipa",
        ];
        if let Some(src) = source("ppsspp") {
            let n = ppsspp_assets.iter().filter(|a| (src.pick)(a)).count();
            assert_eq!(n, 1);
        }
        let duckstation_assets = [
            "DuckStation-arm64.AppImage",
            "DuckStation-armhf.AppImage",
            "DuckStation-x64-SSE2.AppImage",
            "DuckStation-x64.AppImage",
            "duckstation-mac-release.zip",
            "duckstation-windows-arm64-release.zip",
            "duckstation-windows-x64-installer.exe",
            "duckstation-windows-x64-release-symbols.7z",
            "duckstation-windows-x64-release.zip",
        ];
        if let Some(src) = source("duckstation") {
            let n = duckstation_assets.iter().filter(|a| (src.pick)(a)).count();
            assert_eq!(n, 1);
        }
        let dolphin_assets = [
            "dolphin-2609b-universal.dmg",
            "dolphin-2609b-x64.AppImage",
            "dolphin-2609b-x86_64.flatpak",
            "dolphin-2609b-arm64.AppImage",
            "dolphin-2609b-arm64.7z",
            "dolphin-2609b.apk",
            "dolphin-2609b-aarch64.flatpak",
            "dolphin-2609b-x64.7z",
        ];
        if let Some(src) = source("dolphin") {
            let n = dolphin_assets.iter().filter(|a| (src.pick)(a)).count();
            assert_eq!(n, 1);
        }
    }

    #[test]
    fn picks_the_full_tinydroid_package_and_finds_its_versioned_program() {
        let assets = [
            "LICENSE.txt",
            "NOTICE.txt",
            "openjdk-classes-src.tar.gz",
            "SHA256SUMS",
            "tinydroid-v0.11.4-check.zip",
            "tinydroid-v0.11.4-linux-x86_64.tar.xz",
            "tinydroid-v0.11.4.exe",
            "tinydroid-v0.11.4.zip",
        ];
        let picked: Vec<_> = assets.iter().filter(|a| is_tinydroid_zip(a)).collect();
        assert_eq!(picked, [&"tinydroid-v0.11.4.zip"]);

        let dir = std::env::temp_dir().join(format!("nano-tinydroid-exe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let folder = dir.join("tinydroid-windows");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("README.txt"), b"x").unwrap();
        fs::write(folder.join("Check.cmd"), b"x").unwrap();
        assert_eq!(find_file(&dir, TINYDROID_EXE, 0), None);
        let exe = folder.join("tinydroid-v0.11.4.exe");
        fs::write(&exe, b"x").unwrap();
        assert_eq!(find_file(&dir, TINYDROID_EXE, 0), Some(exe));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exe_suffix_matches_inside_app_bundle() {
        let dir = std::env::temp_dir().join("nano_find_file_test");
        let _ = fs::remove_dir_all(&dir);
        let exe = dir.join("PCSX2-v1.app/Contents/MacOS/PCSX2");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"x").unwrap();
        assert_eq!(find_file(&dir, ".app/Contents/MacOS/PCSX2", 0), Some(exe));
        let _ = fs::remove_dir_all(&dir);
    }
}
