//! Embeds assets/icons/nano.ico as the Windows .exe icon (Explorer, taskbar, Alt+Tab).
fn main() {
    println!("cargo:rerun-if-changed=assets/icons/nano.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/nano.ico");
        res.set("ProductName", "Nano");
        res.set("FileDescription", "Nano emulator launcher");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the app icon: {e}");
        }
    }
}
