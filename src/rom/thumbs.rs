//! Small card-sized copies of cover art and banner art. A card is 180x270 points;
//! decoding a full-size cover or banner for every card costs megabytes each, while
//! an 180x270 copy costs under 200 KB decoded and a 480x270 banner under 520 KB.

use std::path::{Path, PathBuf};

const W: u32 = 180;
const H: u32 = 270;
const SHELF_W: u32 = 480;
const SHELF_H: u32 = 270;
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

/// `banner.jpg` -> `banner_shelf.jpg`: a 480x270 landscape copy for shelf cards (~0.5 MB decoded).
pub fn shelf_path(media: &Path) -> PathBuf {
    let stem = media.file_stem().and_then(|s| s.to_str()).unwrap_or("media");
    media.with_file_name(format!("{stem}_shelf.jpg"))
}

/// The small shelf copy of a backdrop, once it exists. None until `make_banner_thumbs`
/// has run, so a shelf card can use the cover copy instead of decoding a full-size banner.
pub fn shelf_thumb(media: &str) -> Option<PathBuf> {
    let shelf = shelf_path(&PathBuf::from(media));
    shelf.exists().then_some(shelf)
}

/// The picture a 16:9 shelf card should show for a backdrop: the small copy when present.
pub fn shelf_image(media: &str) -> PathBuf {
    shelf_thumb(media).unwrap_or_else(|| PathBuf::from(media))
}

/// Make the small landscape copies of a banner (Home shelf and big hero backdrop).
/// Returns the shelf copy, or None if the picture can't be read.
pub fn make_banner_thumbs(banner: &Path) -> Option<PathBuf> {
    let out = shelf_path(banner);
    let img = image::open(banner).ok()?;
    let shelf = img.resize_to_fill(SHELF_W, SHELF_H, image::imageops::FilterType::Triangle).to_rgb8();
    shelf.save_with_format(&out, image::ImageFormat::Jpeg).ok()?;
    // Hero copy: only shrink, never enlarge a small banner.
    if img.width() > HERO_W || img.height() > HERO_H {
        let hero = img.resize_to_fill(HERO_W, HERO_H, image::imageops::FilterType::Triangle).to_rgb8();
        let _ = hero.save_with_format(hero_path(banner), image::ImageFormat::Jpeg);
    }
    Some(out)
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

/// Make small copies for every cover and banner that has none (media saved by older versions).
pub fn backfill(covers: Vec<String>, banners: Vec<String>) {
    for c in covers {
        let cover = PathBuf::from(&c);
        if cover.is_file() && (!thumb_path(&cover).exists() || !hero_path(&cover).exists()) {
            make_thumb(&cover);
        }
    }
    for b in banners {
        let banner = PathBuf::from(&b);
        let hero_missing = !hero_path(&banner).exists() && image::image_dimensions(&banner)
            .map(|(w, h)| w > HERO_W || h > HERO_H)
            .unwrap_or(false);
        if banner.is_file() && (!shelf_path(&banner).exists() || hero_missing) {
            make_banner_thumbs(&banner);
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

    #[test]
    fn makes_small_shelf_and_hero_copies_of_a_banner() {
        let dir = std::env::temp_dir().join(format!("nano-banner-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let banner = dir.join("banner-1.jpg");
        image::RgbImage::from_pixel(1920, 1080, image::Rgb([160, 95, 207]))
            .save_with_format(&banner, image::ImageFormat::Jpeg)
            .unwrap();
        let shelf = make_banner_thumbs(&banner).expect("banner thumb");
        let small = image::open(&shelf).unwrap();
        assert_eq!((small.width(), small.height()), (480, 270));
        assert_eq!(shelf_image(banner.to_str().unwrap()), shelf);
        let hero = image::open(hero_path(&banner)).unwrap();
        assert_eq!((hero.width(), hero.height()), (960, 540));
        let _ = std::fs::remove_dir_all(dir);
    }
}
