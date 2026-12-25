//! A bounded picture cache. GPUI's default keeps every decoded picture forever, so a big
//! library slowly fills memory with covers that scrolled away. This keeps the most recently
//! drawn pictures and drops the rest (they are decoded again from the file if needed).

use gpui_kit::{
    hash, AnyImageCache, App, AppContext, Context, Entity, ImageCache, ImageCacheError, ImageCacheItem,
    ImageCacheProvider, RenderImage, Resource, Window,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Limits for decoded pictures, split into two pools so large hero backdrops can never
/// evict dozens of small shelf/library covers on low-RAM PCs:
/// - Thumbnails: card covers (~195 KB, 180x270) and shelf banners (~520 KB, 480x270).
///   96 entries / 24 MB keeps visible shelves + nearby scroll buffer warm.
/// - Backdrops: hero art (~2 MB, 960x540) and any un-backfilled large banners.
///   6 entries / 16 MB holds the active backdrop, previous cross-fade layer, and any
///   visible un-backfilled banners simultaneously so they never evict each other mid-frame
///   and flicker.
const MAX_THUMBS: usize = 96;
const MAX_THUMB_BYTES: usize = 24 * 1024 * 1024;
const MAX_BACKDROPS: usize = 6;
const MAX_BACKDROP_BYTES: usize = 16 * 1024 * 1024;
/// Only promote un-backfilled images larger than 4 MB into the backdrop pool so regular
/// covers/thumbnails in the Library grid never crowd out and evict the background banner.
const BACKDROP_THRESHOLD_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct CachePool {
    /// Key -> (load handle, last use tick, decoded size in bytes).
    items: HashMap<u64, (ImageCacheItem, u64, usize)>,
    total_bytes: usize,
}

impl CachePool {
    fn evict(
        &mut self,
        max_items: usize,
        max_bytes: usize,
        window: &mut Window,
        cx: &mut App,
        keep: u64,
    ) {
        while self.items.len() > max_items || (self.total_bytes > max_bytes && self.items.len() > 1) {
            let Some(oldest) = self
                .items
                .iter()
                .filter(|(k, _)| **k != keep)
                .min_by_key(|(_, (_, t, _))| *t)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((item, _, bytes)) = self.items.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(bytes);
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, Some(window));
                }
            }
        }
    }

    fn clear_drop(&mut self, cx: &mut App) {
        self.total_bytes = 0;
        for (_, (item, _, _)) in std::mem::take(&mut self.items) {
            if let Some(Ok(image)) = item.get() {
                cx.drop_image(image, None);
            }
        }
    }
}

fn is_backdrop_resource(resource: &Resource) -> bool {
    match resource {
        Resource::Path(path) => path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.contains("_hero."))
            .unwrap_or(false),
        _ => false,
    }
}

pub struct LruImageCache {
    thumbs: CachePool,
    backdrops: CachePool,
    tick: u64,
}

fn image_bytes(item: &ImageCacheItem) -> usize {
    match item.get() {
        Some(Ok(image)) => {
            let size = image.size(0);
            let w = size.width.0.max(0) as usize;
            let h = size.height.0.max(0) as usize;
            w.saturating_mul(h).saturating_mul(4)
        }
        _ => 0,
    }
}

impl LruImageCache {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let e = cx.new(|_cx: &mut Context<Self>| Self {
            thumbs: CachePool::default(),
            backdrops: CachePool::default(),
            tick: 0,
        });
        cx.observe_release(&e, |cache, cx| {
            cache.thumbs.clear_drop(cx);
            cache.backdrops.clear_drop(cx);
        })
        .detach();
        e
    }
}

impl ImageCache for LruImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.tick += 1;
        let key = hash(resource);
        let tick = self.tick;
        let mut in_backdrops = self.backdrops.items.contains_key(&key)
            || (!self.thumbs.items.contains_key(&key) && is_backdrop_resource(resource));

        let (out, bytes) = {
            let pool = if in_backdrops {
                &mut self.backdrops
            } else {
                &mut self.thumbs
            };
            let entry = pool
                .items
                .entry(key)
                .or_insert_with(|| (ImageCacheItem::new(resource, cx), tick, 0));
            entry.1 = tick;
            let out = entry.0.use_image(window);
            let new_bytes = image_bytes(&entry.0);
            if new_bytes != entry.2 {
                pool.total_bytes = pool.total_bytes.saturating_sub(entry.2).saturating_add(new_bytes);
                entry.2 = new_bytes;
            }
            (out, entry.2)
        };

        // If an un-backfilled image decoded larger than the thumbnail threshold, promote it
        // into the backdrop pool so it cannot evict small shelf/library covers.
        if !in_backdrops && bytes > BACKDROP_THRESHOLD_BYTES {
            if let Some(entry) = self.thumbs.items.remove(&key) {
                self.thumbs.total_bytes = self.thumbs.total_bytes.saturating_sub(entry.2);
                self.backdrops.total_bytes = self.backdrops.total_bytes.saturating_add(entry.2);
                self.backdrops.items.insert(key, entry);
                in_backdrops = true;
            }
        }

        if in_backdrops {
            self.backdrops
                .evict(MAX_BACKDROPS, MAX_BACKDROP_BYTES, window, cx, key);
        } else {
            self.thumbs
                .evict(MAX_THUMBS, MAX_THUMB_BYTES, window, cx, key);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn classifies_hero_paths_as_backdrops() {
        let hero = Resource::Path(Arc::from(PathBuf::from("/tmp/game_hero.jpg")));
        let card = Resource::Path(Arc::from(PathBuf::from("/tmp/game_card.jpg")));
        let shelf = Resource::Path(Arc::from(PathBuf::from("/tmp/game_shelf.jpg")));
        assert!(is_backdrop_resource(&hero));
        assert!(!is_backdrop_resource(&card));
        assert!(!is_backdrop_resource(&shelf));
    }

    #[test]
    fn pool_budgets_stay_lean() {
        assert_eq!(MAX_THUMBS, 96);
        assert_eq!(MAX_BACKDROPS, 6);
        assert!(MAX_THUMB_BYTES + MAX_BACKDROP_BYTES <= 40 * 1024 * 1024);
    }
}

/// Hands the window's one shared cache to every picture below it.
pub struct LruProvider(pub Entity<LruImageCache>);

impl ImageCacheProvider for LruProvider {
    fn provide(&mut self, _window: &mut Window, _cx: &mut App) -> AnyImageCache {
        self.0.clone().into()
    }
}
