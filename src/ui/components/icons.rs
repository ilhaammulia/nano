//! Small vector icons drawn from embedded SVG, tinted to any theme colour. Replaces text
//! symbols (▶ ★ ☁ ⚙) that some Windows fonts draw as empty boxes.

use gpui_kit::prelude::*;
use gpui_kit::{img, px, Image, ImageFormat};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Play,
    Star,
    StarOutline,
    Cloud,
    Gear,
    Grid,
    Plus,
    Clock,
    Search,
    ArrowLeft,
    Check,
    Download,
    Gamepad,
    Disc,
    /// Handheld with screen and buttons (PPSSPP).
    Handheld,
    /// Upright console with a disc slot (PCSX2).
    Console,
    /// Folded newspaper / RSS feed icon.
    News,
    /// Arrow leaving a rounded square (open external link).
    ExternalLink,
    Calendar,
    Palette,
    Info,
    Trophy,
    Chat,
    Folder,
}

fn path(icon: Icon) -> &'static str {
    match icon {
        Icon::Play => r#"<path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5z" fill="C"/>"#,
        Icon::Star => r#"<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6-4.9-4.6 6.6-.8z" fill="C"/>"#,
        Icon::StarOutline => r#"<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6-4.9-4.6 6.6-.8z" fill="none" stroke="C" stroke-width="2" stroke-linejoin="round"/>"#,
        Icon::Cloud => r#"<path d="M7 19h10.5a4.5 4.5 0 0 0 .6-8.96A6 6 0 0 0 6.5 9.1 5 5 0 0 0 7 19z" fill="C"/>"#,
        Icon::Gear => r#"<path d="M19.4 13a7.5 7.5 0 0 0 0-2l2.1-1.6-2-3.5-2.5 1a7.4 7.4 0 0 0-1.7-1L15 3h-4l-.4 2.9a7.4 7.4 0 0 0-1.7 1l-2.5-1-2 3.5L6.5 11a7.5 7.5 0 0 0 0 2l-2.1 1.6 2 3.5 2.5-1a7.4 7.4 0 0 0 1.7 1L11 21h4l.4-2.9a7.4 7.4 0 0 0 1.7-1l2.5 1 2-3.5zM13 15.5a3.5 3.5 0 1 1 0-7 3.4 3.4 0 0 1 0 7z" fill="C" fill-rule="evenodd" transform="translate(-1 0)"/>"#,
        Icon::Grid => r#"<g fill="C"><rect x="3" y="3" width="8" height="8" rx="2"/><rect x="13" y="3" width="8" height="5" rx="2"/><rect x="13" y="10" width="8" height="11" rx="2"/><rect x="3" y="13" width="8" height="8" rx="2"/></g>"#,
        Icon::Plus => r#"<path d="M12 5v14M5 12h14" fill="none" stroke="C" stroke-width="2.4" stroke-linecap="round"/>"#,
        Icon::Clock => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/></g>"#,
        Icon::Search => r#"<g fill="none" stroke="C" stroke-width="2.2" stroke-linecap="round"><circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.5 15.5L21 21"/></g>"#,
        Icon::ArrowLeft => r#"<path d="M15 5l-7 7 7 7" fill="none" stroke="C" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
        Icon::Check => r#"<path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="C" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
        Icon::Download => r#"<g fill="none" stroke="C" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11"/><path d="M7.5 11L12 15.5 16.5 11"/><path d="M4.5 19.5h15"/></g>"#,
        Icon::Gamepad => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6.5 7h11a4 4 0 0 1 3.9 3.1l1.1 5.4a2.6 2.6 0 0 1-4.5 2.2L16.5 16h-9l-1.5 1.7a2.6 2.6 0 0 1-4.5-2.2l1.1-5.4A4 4 0 0 1 6.5 7z"/><path d="M8 10.5v4M6 12.5h4"/><circle cx="15.5" cy="11.5" r=".6" fill="C"/><circle cx="17.8" cy="13.5" r=".6" fill="C"/></g>"#,
        Icon::Handheld => r#"<g fill="none" stroke="C" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="1.5" y="6.5" width="21" height="11" rx="4"/><rect x="7.5" y="8.5" width="9" height="7" rx="1.2"/><path d="M4 10.5v3M2.5 12h3"/><circle cx="19" cy="11" r=".5" fill="C"/><circle cx="19" cy="13.2" r=".5" fill="C"/></g>"#,
        Icon::Console => r#"<g fill="none" stroke="C" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="7" y="2.5" width="10" height="19" rx="2"/><path d="M9.5 7h5M9.5 10h5"/><circle cx="12" cy="16.2" r="1.6"/></g>"#,
        Icon::Disc => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/></g>"#,
        Icon::News => r#"<g fill="none" stroke="C" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5.5A1.5 1.5 0 0 1 5.5 4h11A1.5 1.5 0 0 1 18 5.5V19a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 4 19z"/><path d="M18 8.5h1.5A1.5 1.5 0 0 1 21 10v8a2.5 2.5 0 0 1-2.5 2.5H16"/><path d="M7.5 8.5h7M7.5 12h7M7.5 15.5h4.5"/></g>"#,
        Icon::ExternalLink => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 4h6v6"/><path d="M10 14L20 4"/><path d="M19 13v5.5a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 4 18.5v-12A1.5 1.5 0 0 1 5.5 5H11"/></g>"#,
        Icon::Calendar => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="5" width="17" height="15.5" rx="3"/><path d="M3.5 10h17M8 3v4M16 3v4"/></g>"#,
        Icon::Palette => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a9 9 0 1 0 0 18c1.4 0 2-.9 2-1.9 0-1.3-1-1.6-1-2.8 0-1 .8-1.8 1.9-1.8H17a4 4 0 0 0 4-4C21 6.3 17 3 12 3z"/><circle cx="7.8" cy="11.5" r=".7" fill="C"/><circle cx="10.5" cy="7.5" r=".7" fill="C"/><circle cx="15.2" cy="7.8" r=".7" fill="C"/></g>"#,
        Icon::Info => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.6v.1"/></g>"#,
        Icon::Trophy => r#"<g fill="none" stroke="C" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7.5 4h9v6a4.5 4.5 0 0 1-9 0z"/><path d="M7.5 5.5H4V7a3.5 3.5 0 0 0 3.5 3.5M16.5 5.5H20V7a3.5 3.5 0 0 1-3.5 3.5M12 14.5V20M8.5 20h7"/></g>"#,
        Icon::Chat => r#"<path d="M6.5 4.5h11A3 3 0 0 1 20.5 7.5v6a3 3 0 0 1-3 3H12l-4.5 3.5v-3.5h-1a3 3 0 0 1-3-3v-6a3 3 0 0 1 3-3z" fill="none" stroke="C" stroke-width="2" stroke-linejoin="round"/>"#,
        Icon::Folder => r#"<path d="M3.5 7A2.5 2.5 0 0 1 6 4.5h3.5l2.5 3h6A2.5 2.5 0 0 1 20.5 10v7a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 17z" fill="none" stroke="C" stroke-width="2" stroke-linejoin="round"/>"#,
    }
}

fn image(icon: Icon, color: &str) -> Arc<Image> {
    static CACHE: OnceLock<Mutex<HashMap<(Icon, String), Arc<Image>>>> = OnceLock::new();
    let color = color[..color.len().min(7)].to_string();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    cache
        .entry((icon, color.clone()))
        .or_insert_with(|| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 24 24">{}</svg>"#,
                path(icon).replace("\"C\"", &format!("\"{color}\""))
            );
            Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
        })
        .clone()
}

/// An icon `size` px square in the given `#RRGGBB` colour.
pub fn icon(icon: Icon, size: f32, color: &str) -> gpui_kit::Img {
    img(image(icon, color)).size(px(size)).flex_none()
}

/// The icon for an emulator, by its id (`ppsspp`, `pcsx2`) or the platform it plays.
pub fn emulator_icon(id_or_platform: &str) -> Icon {
    match id_or_platform.to_lowercase().as_str() {
        "ppsspp" | "psp" => Icon::Handheld,
        "pcsx2" | "ps2" => Icon::Console,
        "duckstation" | "ps1" | "psx" => Icon::Console,
        "dolphin" | "gc" | "gamecube" => Icon::Console,
        "azahar" | "citra" | "3ds" => Icon::Handheld,
        "tinydroid" | "android" => Icon::Handheld,
        _ => Icon::Gamepad,
    }
}

/// The emulator's own logo, `size` px square. Falls back to a gamepad for unknown ones.
pub fn emulator_logo(id_or_platform: &str, size: f32) -> gpui_kit::Img {
    static PCSX2: OnceLock<Arc<Image>> = OnceLock::new();
    static PPSSPP: OnceLock<Arc<Image>> = OnceLock::new();
    static AZAHAR: OnceLock<Arc<Image>> = OnceLock::new();
    static DUCKSTATION: OnceLock<Arc<Image>> = OnceLock::new();
    static DOLPHIN: OnceLock<Arc<Image>> = OnceLock::new();
    static ANDROID: OnceLock<Arc<Image>> = OnceLock::new();
    let logo = match id_or_platform.to_lowercase().as_str() {
        "pcsx2" | "ps2" => PCSX2
            .get_or_init(|| {
                Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../../assets/emulators/pcsx2.png").to_vec()))
            })
            .clone(),
        "ppsspp" | "psp" => PPSSPP
            .get_or_init(|| {
                {
                    // The renderer drops the whole logo when it meets the drop-shadow filter.
                    let svg = include_str!("../../../assets/emulators/ppsspp.svg").replace(";filter:url(#cvfj)", "");
                    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
                }
            })
            .clone(),
        "azahar" | "citra" | "3ds" => AZAHAR
            .get_or_init(|| {
                Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../../assets/emulators/azahar.png").to_vec()))
            })
            .clone(),
        "duckstation" | "ps1" | "psx" => DUCKSTATION
            .get_or_init(|| {
                Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../../assets/emulators/duckstation.png").to_vec()))
            })
            .clone(),
        "dolphin" | "gc" | "gamecube" => DOLPHIN
            .get_or_init(|| {
                Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../../assets/emulators/dolphin.png").to_vec()))
            })
            .clone(),
        // Nano's own drawing: Tinydroid's logo is not free for every use.
        "tinydroid" | "android" => ANDROID
            .get_or_init(|| {
                Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../../assets/emulators/android.svg").to_vec()))
            })
            .clone(),
        _ => return img(image(Icon::Gamepad, "#FFFFFF")).size(px(size)).flex_none(),
    };
    img(logo).size(px(size)).flex_none()
}
