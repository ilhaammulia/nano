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
}

fn path(icon: Icon) -> &'static str {
    match icon {
        Icon::Play => r#"<path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5z" fill="C"/>"#,
        Icon::Star => r#"<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6-4.9-4.6 6.6-.8z" fill="C"/>"#,
        Icon::StarOutline => r#"<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6-4.9-4.6 6.6-.8z" fill="none" stroke="C" stroke-width="2" stroke-linejoin="round"/>"#,
        Icon::Cloud => r#"<path d="M7 19h10.5a4.5 4.5 0 0 0 .6-8.96A6 6 0 0 0 6.5 9.1 5 5 0 0 0 7 19z" fill="C"/>"#,
        Icon::Gear => r#"<path d="M19.4 13a7.5 7.5 0 0 0 0-2l2.1-1.6-2-3.5-2.5 1a7.4 7.4 0 0 0-1.7-1L15 3h-4l-.4 2.9a7.4 7.4 0 0 0-1.7 1l-2.5-1-2 3.5L6.5 11a7.5 7.5 0 0 0 0 2l-2.1 1.6 2 3.5 2.5-1a7.4 7.4 0 0 0 1.7 1L11 21h4l.4-2.9a7.4 7.4 0 0 0 1.7-1l2.5 1 2-3.5zM13 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7z" fill="C" fill-rule="evenodd" transform="translate(-1 0)"/>"#,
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
