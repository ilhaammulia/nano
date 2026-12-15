//! Recursive folder scan + ISO9660/UDF disc serial parser (SYSTEM.CNF / PARAM.SFO).
pub fn extract_serial(_rom_path: &str) -> Option<String> {
    // TODO Phase 3: read SYSTEM.CNF (PS2) / PARAM.SFO (PSP); fallback regex-cleaned filename.
    None
}
