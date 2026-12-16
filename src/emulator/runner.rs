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
    let args = engine.launch_args.replace("{rom_path}", rom_path);
    let mut cmd = Command::new(&engine.exe_path);
    cmd.args(args.split_whitespace());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no flashing console while the emulator runs.
        cmd.creation_flags(0x0800_0000);
    }

    let child = cmd.spawn()?;
    Ok(LaunchHandle { child })
}
