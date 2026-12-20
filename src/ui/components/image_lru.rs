//! A bounded picture cache. GPUI's default keeps every decoded picture forever, so a big
//! library slowly fills memory with covers that scrolled away. This keeps the most recently
//! drawn pictures and drops the rest (they are decoded again from the file if needed).

use gpui_kit::{
    hash, AnyImageCache, App, AppContext, Context, Entity, ImageCache, ImageCacheError, ImageCacheItem,
    ImageCacheProvider, RenderImage, Resource, Window,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Limits for decoded pictures. Cards are ~0.2 MB, shelf banners ~0.5 MB and hero art
/// ~2 MB, so 12 MB covers every visible picture plus a few screens around it, and 24
/// entries also bound how many decodes can be in flight during fast navigation.
const MAX_IMAGES: usize = 24;
const MAX_BYTES: usize = 12 * 1024 * 1024;

pub struct LruImageCache {
    /// Key -> (load handle, last use tick, decoded size in bytes).
    items: HashMap<u64, (ImageCacheItem, u64, usize)>,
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
        let e = cx.new(|_cx: &mut Context<Self>| Self { items: HashMap::new(), tick: 0 });
        cx.observe_release(&e, |cache, cx| {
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
        loop {
            let total: usize = self.items.values().map(|(_, _, b)| *b).sum();
            let over_bytes = total > MAX_BYTES && self.items.len() > 1;
            if self.items.len() <= MAX_IMAGES && !over_bytes {
                break;
            }
            let Some(oldest) = self
                .items
                .iter()
                .filter(|(k, _)| **k != keep)
                .min_by_key(|(_, (_, t, _))| *t)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((item, _, _)) = self.items.remove(&oldest) {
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
            entry.2 = image_bytes(&entry.0);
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
