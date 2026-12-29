//! Seamless process spawner: launch veil, CREATE_NO_WINDOW, Guide+Start exit chord.
//!
//! Spawns an emulator headless/fullscreen and returns a handle the UI can use to
//! terminate it on the exit chord and to detect when it has exited.
use crate::core::models::EmulatorEngine;
use std::io;
use std::process::{Child, Command};

/// Opaque handle to a running emulator process.
pub struct LaunchHandle {
    child: Child,
    /// "ppsspp", "pcsx2", "tinydroid" or "" for any other emulator.
    kind: &'static str,
    /// Folder whose `.nano_resume` file marks a state saved on quit (PPSSPP).
    resume_dir: Option<std::path::PathBuf>,
    esc_prev: bool,
    /// Set for an emulator that replaces its own process while it runs (Tinydroid).
    #[cfg(windows)]
    job: Option<crate::emulator::winjob::Job>,
}

impl LaunchHandle {
    /// Terminate the emulator (exit chord). Best-effort; ignores errors.
    pub fn terminate(&mut self) {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.kill();
        }
        let _ = self.child.kill();
    }

    /// Close the emulator, saving a state first where it can (PPSSPP quick-save, PCSX2
    /// resume state). Blocks for a few seconds on Windows, so call it off the UI thread.
    pub fn shutdown(mut self) {
        #[cfg(windows)]
        {
            if let Some(job) = &self.job {
                job.stop(std::time::Duration::from_secs(12));
                // Already gone by now, unless Windows could not list the processes.
                let _ = self.child.kill();
                let _ = self.child.wait();
                return;
            }
            if self.kind == "ppsspp" || self.kind == "pcsx2" {
                let saved = crate::emulator::winctl::graceful_stop(&mut self.child, self.kind == "ppsspp");
                if saved {
                    if let Some(dir) = &self.resume_dir {
                        let _ = std::fs::write(dir.join(".nano_resume"), "1");
                    }
                }
                let _ = self.child.wait();
                return;
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// OS id of the emulator process.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Does this emulator quit on Esc through Nano (so a state can be saved first)?
    pub fn watches_escape(&self) -> bool {
        cfg!(windows) && self.kind == "ppsspp"
    }

    /// True once, when Esc goes down while the emulator window has focus.
    pub fn esc_pressed(&mut self) -> bool {
        #[cfg(windows)]
        {
            if !self.watches_escape() {
                return false;
            }
            let down = crate::emulator::winctl::is_foreground(self.child.id())
                && crate::emulator::winctl::esc_down();
            let fired = down && !self.esc_prev;
            self.esc_prev = down;
            return fired;
        }
        #[cfg(not(windows))]
        false
    }

    /// Non-blocking poll: returns `Some` once the emulator has exited.
    pub fn try_wait(&mut self) -> Option<io::Result<std::process::ExitStatus>> {
        let ended = self.child.try_wait().transpose();
        #[cfg(windows)]
        if ended.is_some() && self.job.as_ref().is_some_and(|job| job.is_running()) {
            return None;
        }
        ended
    }

    /// Only one Tinydroid can run on a computer: a second one hands the app to the open
    /// window and ends at once.
    pub fn single_instance(&self) -> bool {
        self.kind == "tinydroid"
    }

    /// Block until the emulator exits.
    pub fn wait(mut self) -> io::Result<std::process::ExitStatus> {
        self.child.wait()
    }
}

/// Fill in the launch arguments. Each word stays one argument, also when the path that
/// replaces a placeholder contains spaces.
fn build_args(launch_args: &str, rom: &str, app_data: &str) -> Vec<String> {
    launch_args
        .split_whitespace()
        .map(|token| match token {
            "{rom_path}" => rom.to_string(),
            "{app_data}" => app_data.to_string(),
            other => other.replace("{rom_path}", rom),
        })
        .collect()
}

/// Spawn `engine` headless/fullscreen with `rom_path` substituted into its
/// launch args.
pub fn launch(engine: &EmulatorEngine, rom_path: &str) -> io::Result<LaunchHandle> {
    // Always hand the emulator an absolute path, and keep it as ONE argument: ROM paths
    // often contain spaces, and splitting them makes the emulator open without a game.
    let rom = std::fs::canonicalize(rom_path)
        .map(|p| {
            let s = p.to_string_lossy().to_string();
            // canonicalize adds a \\?\ prefix on Windows that emulators do not understand.
            s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
        })
        .unwrap_or_else(|_| rom_path.to_string());
    if !std::path::Path::new(&rom).exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("game file not found: {rom_path}")));
    }

    // PPSSPP keeps saves and save states beside the program when a `memstick` folder exists.
    if let Some(dir) = std::path::Path::new(&engine.exe_path).parent() {
        let is_ppsspp = std::path::Path::new(&engine.exe_path)
            .file_stem()
            .map(|n| n.to_string_lossy().to_lowercase().contains("ppsspp"))
            .unwrap_or(false);
        if is_ppsspp && dir.is_dir() {
            let _ = std::fs::create_dir_all(dir.join("memstick"));
        }
    }

    let exe_stem = std::path::Path::new(&engine.exe_path)
        .file_stem()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind: &'static str = if exe_stem.contains("ppsspp") {
        "ppsspp"
    } else if exe_stem.contains("pcsx2") {
        "pcsx2"
    } else if exe_stem.contains("tinydroid") {
        "tinydroid"
    } else {
        ""
    };
    let exe_dir = std::path::Path::new(&engine.exe_path).parent().map(|d| d.to_path_buf());
    let resume_dir = exe_dir.as_ref().map(|d| d.join("memstick")).filter(|d| d.is_dir());

    // PCSX2 stores a resume state when it is closed politely, if this is switched on.
    if cfg!(windows) && kind == "pcsx2" {
        if let Some(dir) = &exe_dir {
            let ini = dir.join("inis").join("PCSX2.ini");
            if ini.is_file() {
                let _ = crate::emulator::preflight::enable_pcsx2_resume(&ini.to_string_lossy());
            }
        }
    }

    // On Windows Nano watches Esc itself for PPSSPP, so the game can save before it closes.
    let own_escape = cfg!(windows) && kind == "ppsspp";
    let mut resume_flag = false;
    if own_escape {
        if let Some(dir) = &resume_dir {
            let marker = dir.join(".nano_resume");
            if marker.exists() {
                resume_flag = true;
                let _ = std::fs::remove_file(marker);
            }
        }
    }

    let mut cmd = Command::new(&engine.exe_path);
    if resume_flag {
        cmd.arg("--load-newest-state");
    }
    let app_data = crate::emulator::installer::android_data_dir();
    if kind == "tinydroid" {
        std::fs::create_dir_all(&app_data)?;
    }
    for arg in build_args(&engine.launch_args, &rom, &app_data.to_string_lossy()) {
        if own_escape && arg == "--escape-exit" {
            continue;
        }
        cmd.arg(arg);
    }
    // Emulators look for their data files next to the program.
    if let Some(dir) = std::path::Path::new(&engine.exe_path).parent() {
        if dir.is_dir() {
            cmd.current_dir(dir);
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no flashing console while the emulator runs.
        cmd.creation_flags(0x0800_0000);
    }

    let child = cmd.spawn()?;
    #[cfg(windows)]
    let job = if kind == "tinydroid" {
        std::path::Path::new(&engine.exe_path)
            .file_name()
            .and_then(|name| crate::emulator::winjob::Job::follow(&child, &name.to_string_lossy()))
    } else {
        None
    };
    Ok(LaunchHandle {
        child,
        kind,
        resume_dir,
        esc_prev: true,
        #[cfg(windows)]
        job,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_apps_get_their_own_data_folder_and_paths_stay_whole() {
        let engine = crate::emulator::registry::default_profiles()
            .into_iter()
            .find(|e| e.id == "tinydroid")
            .unwrap();
        assert_eq!(
            build_args(&engine.launch_args, "C:/My Games/A {app_data}.apk", "D:/Nano 2/data/android"),
            ["--no-stats", "--no-adb", "--data", "D:/Nano 2/data/android", "C:/My Games/A {app_data}.apk"]
        );
        assert!(crate::emulator::installer::android_data_dir().is_absolute());
    }
}
