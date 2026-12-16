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
}

impl LaunchHandle {
    /// Terminate the emulator (exit chord). Best-effort; ignores errors.
    pub fn terminate(&mut self) {
        let _ = self.child.kill();
    }

    /// Non-blocking poll: returns `Some` once the emulator has exited.
    pub fn try_wait(&mut self) -> Option<io::Result<std::process::ExitStatus>> {
        self.child.try_wait().transpose()
    }

    /// Block until the emulator exits.
    pub fn wait(mut self) -> io::Result<std::process::ExitStatus> {
        self.child.wait()
    }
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

    let mut cmd = Command::new(&engine.exe_path);
    for token in engine.launch_args.split_whitespace() {
        if token == "{rom_path}" {
            cmd.arg(&rom);
        } else {
            cmd.arg(token.replace("{rom_path}", &rom));
        }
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
    Ok(LaunchHandle { child })
}
