//! Auto-patches emulator .ini files before launch to suppress popups/menus:
//! EnableAutoUpdate = false, SetupWizardCompleted = true, Slot1_Type = Folder.
pub fn patch_pcsx2_ini(_ini_path: &str) -> std::io::Result<()> {
    // TODO Phase 2: persist the above keys into PCSX2.ini.
    Ok(())
}

pub fn patch_ppsspp_ini(_ini_path: &str) -> std::io::Result<()> {
    // TODO Phase 2: suppress first-run wizard and update popups.
    Ok(())
}
