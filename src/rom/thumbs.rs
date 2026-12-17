//! Small card-sized copies of cover art. A card is 180x270 points; decoding a full-size
//! cover for every card costs megabytes each, an 180x270 copy costs under 200 KB decoded.

use std::path::{Path, PathBuf};

const W: u32 = 180;
const H: u32 = 270;
const HERO_W: u32 = 960;
const HERO_H: u32 = 540;

/// `cover.jpg` -> `cover_hero.jpg`: a 960x540 copy for the big Home hero (about 1.5 MB decoded).
pub fn hero_path(cover: &Path) -> PathBuf {
    let stem = cover.file_stem().and_then(|s| s.to_str()).unwrap_or("cover");
    cover.with_file_name(format!("{stem}_hero.jpg"))
}

/// The picture the hero should show: the 960x540 copy when there is one.
pub fn hero_image(cover: &str) -> PathBuf {
    let cover = PathBuf::from(cover);
    let hero = hero_path(&cover);
    if hero.exists() { hero } else { cover }
}

/// `cover.jpg` -> `cover_card.jpg` in the same folder.
pub fn thumb_path(cover: &Path) -> PathBuf {
    let stem = cover.file_stem().and_then(|s| s.to_str()).unwrap_or("cover");
    cover.with_file_name(format!("{stem}_card.jpg"))
}

/// Make (or refresh) the card-sized copy. Returns its path, or None if the picture can't be read.
pub fn make_thumb(cover: &Path) -> Option<PathBuf> {
    let out = thumb_path(cover);
    let img = image::open(cover).ok()?;
    let small = img.resize_to_fill(W, H, image::imageops::FilterType::Triangle).to_rgb8();
    small.save_with_format(&out, image::ImageFormat::Jpeg).ok()?;
    // Hero copy: only shrink, never enlarge a small picture.
    let hero = if img.width() > HERO_W {
        img.resize_to_fill(HERO_W, HERO_H, image::imageops::FilterType::Triangle).to_rgb8()
    } else {
        img.to_rgb8()
    };
    let _ = hero.save_with_format(hero_path(cover), image::ImageFormat::Jpeg);
    Some(out)
}

/// The picture a card should show: the small copy when there is one.
pub fn card_image(cover: &str) -> PathBuf {
    let cover = PathBuf::from(cover);
    let thumb = thumb_path(&cover);
    if thumb.exists() { thumb } else { cover }
}

/// Make small copies for every cover that has none (covers saved by older versions).
pub fn backfill(covers: Vec<String>) {
    for c in covers {
        let cover = PathBuf::from(&c);
        if cover.is_file() && (!thumb_path(&cover).exists() || !hero_path(&cover).exists()) {
            make_thumb(&cover);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_small_card_copy() {
        let dir = std::env::temp_dir().join(format!("nano-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cover = dir.join("cover.jpg");
        image::RgbImage::from_pixel(1920, 1080, image::Rgb([160, 95, 207]))
            .save_with_format(&cover, image::ImageFormat::Jpeg)
            .unwrap();
        let thumb = make_thumb(&cover).expect("thumb");
        let small = image::open(&thumb).unwrap();
        assert_eq!((small.width(), small.height()), (180, 270));
        assert_eq!(card_image(cover.to_str().unwrap()), thumb);
        let _ = std::fs::remove_dir_all(dir);
    }
}
