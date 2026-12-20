//! A bounded picture cache. GPUI's default keeps every decoded picture forever, so a big
//! library slowly fills memory with covers that scrolled away. This keeps the most recently
//! drawn pictures and drops the rest (they are decoded again from the file if needed).

use gpui_kit::{
    hash, AnyImageCache, App, AppContext, Context, Entity, ImageCache, ImageCacheError, ImageCacheItem,
    ImageCacheProvider, RenderImage, Resource, Window,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Limits for decoded pictures. Card thumbnails are ~195 KB decoded (180x270), shelf
/// banners ~520 KB (480x270) and hero art ~2 MB (960x540). Keeping up to 96 entries /
/// 36 MB prevents scroll thrashing in large libraries while still bounding memory tightly.
const MAX_IMAGES: usize = 96;
const MAX_BYTES: usize = 36 * 1024 * 1024;

pub struct LruImageCache {
    /// Key -> (load handle, last use tick, decoded size in bytes).
    items: HashMap<u64, (ImageCacheItem, u64, usize)>,
    total_bytes: usize,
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
            items: HashMap::new(),
            total_bytes: 0,
            tick: 0,
        });
        cx.observe_release(&e, |cache, cx| {
            cache.total_bytes = 0;
            for (_, (item, _, _)) in std::mem::take(&mut cache.items) {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        e
    }

    fn evict(&mut self, window: &mut Window, cx: &mut App, keep: u64) {
        while self.items.len() > MAX_IMAGES || (self.total_bytes > MAX_BYTES && self.items.len() > 1) {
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
        let out = {
            let entry = self
                .items
                .entry(key)
                .or_insert_with(|| (ImageCacheItem::new(resource, cx), tick, 0));
            entry.1 = tick;
            let out = entry.0.use_image(window);
            let new_bytes = image_bytes(&entry.0);
            if new_bytes != entry.2 {
                self.total_bytes = self.total_bytes.saturating_sub(entry.2).saturating_add(new_bytes);
                entry.2 = new_bytes;
            }
            out
        };
        self.evict(window, cx, key);
        out
    }
}

/// Hands the window's one shared cache to every picture below it.
pub struct LruProvider(pub Entity<LruImageCache>);

impl ImageCacheProvider for LruProvider {
    fn provide(&mut self, _window: &mut Window, _cx: &mut App) -> AnyImageCache {
        self.0.clone().into()
    }
}
