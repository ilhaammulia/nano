//! A bounded picture cache. GPUI's default keeps every decoded picture forever, so a big
//! library slowly fills memory with covers that scrolled away. This keeps the most recently
//! drawn pictures and drops the rest (they are decoded again from the file if needed).

use gpui_kit::{
    hash, AnyImageCache, App, AppContext, Context, Entity, ImageCache, ImageCacheError, ImageCacheItem,
    ImageCacheProvider, RenderImage, Resource, Window,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Most pictures kept decoded at once (cards are ~0.2 MB, hero art ~2 MB).
/// Kept modest for low-RAM handhelds while comfortably covering visible shelves and transitions.
const MAX_IMAGES: usize = 48;

pub struct LruImageCache {
    items: HashMap<u64, (ImageCacheItem, u64)>,
    tick: u64,
}

impl LruImageCache {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let e = cx.new(|_cx: &mut Context<Self>| Self { items: HashMap::new(), tick: 0 });
        cx.observe_release(&e, |cache, cx| {
            for (_, (item, _)) in std::mem::take(&mut cache.items) {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        e
    }

    fn evict(&mut self, window: &mut Window, cx: &mut App) {
        while self.items.len() > MAX_IMAGES {
            let Some(oldest) = self.items.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| *k) else {
                break;
            };
            if let Some((item, _)) = self.items.remove(&oldest) {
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
            let entry = self.items.entry(key).or_insert_with(|| (ImageCacheItem::new(resource, cx), tick));
            entry.1 = tick;
            entry.0.use_image(window)
        };
        self.evict(window, cx);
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
