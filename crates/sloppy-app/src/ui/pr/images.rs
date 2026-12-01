//! owner: D7-WP5 — 70 §7.19, S16: Images (§3.4)

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rune::{Image, ImageCache, Waker};

enum Slot {
    Loading,
    /// loaded, decoding on the cache's worker
    Decoding(Image),
    Ready(Image),
    /// with the URL that failed: one signed anew is tried again
    Failed(String),
}

/// What an image is kept under: its URL without the signature GitHub puts on a private repo's images
/// (`?jwt=..`), which is new in every reload of the page, so the picture was fetched again each time (every 30 s
/// on a pull request) with its placeholder shown meanwhile, and the page under it jumped.
fn key(url: &str) -> &str {
    url.split_once("?jwt=").map_or(url, |(base, _)| base)
}

#[derive(Default)]
struct Slots {
    map: HashMap<String, Slot>,
    /// a slot changed since `poll` last said so
    dirty: bool,
}

impl Slots {
    /// A decoded image is ready, or failed.
    fn settle(&mut self, key: &str) {
        let Some(Slot::Decoding(img)) = self.map.get(key) else {
            return;
        };
        if !img.is_ready() {
            return;
        }
        let slot = if img.error().is_some() {
            Slot::Failed(String::new())
        } else {
            Slot::Ready(img.clone())
        };
        self.map.insert(key.to_string(), slot);
        self.dirty = true;
    }
}

/// Fetched GitHub images by URL. `ponytail:` never evicted (70 §3.4). A clone shares the slots (gh_markdown hands
/// one to kit Markdown).
#[derive(Clone)]
pub struct Images {
    cache: Arc<ImageCache>,
    slots: Arc<Mutex<Slots>>,
    waker: Waker,
    /// bumped by `poll` when a handed-out image finished decoding; part of the `gh_markdown` memo key (SP-MD R4)
    generation: u64,
}

impl Images {
    /// Once, in the app's `setup`.
    pub fn new(waker: Waker) -> Self {
        Images {
            cache: Arc::new(ImageCache::new(waker.clone())),
            slots: Arc::default(),
            waker,
            generation: 0,
        }
    }

    /// None until fetched and decoded; starts the fetch. None (and no fetch) unless `from_github(url)`.
    // GAP(D7-WP0-2): 70 §3.4 has `&mut self`; views get `&AppState`, so it is `&self` over the Mutex.
    pub fn get(&self, url: &str) -> Option<Image> {
        if !sloppy_gh::images::from_github(url) {
            return None;
        }
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let key = key(url);
        slots.settle(key);
        match slots.map.get(key) {
            Some(Slot::Ready(img)) => return Some(img.clone()),
            Some(Slot::Failed(tried)) if !tried.is_empty() && tried != url => {}
            Some(_) => return None,
            None => {}
        }
        slots.map.insert(key.to_string(), Slot::Loading);
        drop(slots);
        let (key, url, cache, slots, waker) = (
            key.to_string(),
            url.to_string(),
            self.cache.clone(),
            self.slots.clone(),
            self.waker.clone(),
        );
        sloppy_core::spawn(async move {
            let loaded = sloppy_gh::images::fetch_image(&url).await;
            let mut slots = slots.lock().unwrap_or_else(|e| e.into_inner());
            match loaded {
                // the cache wakes the app itself when it has decoded
                Ok(bytes) => {
                    slots.map.insert(key, Slot::Decoding(cache.load(bytes)));
                }
                Err(_) => {
                    slots.map.insert(key, Slot::Failed(url));
                    slots.dirty = true;
                    drop(slots);
                    waker();
                }
            }
        });
        None
    }

    /// An image file on this machine (a pasted one), as `get`: None until decoded or when it can't be.
    pub fn file(&self, path: &str) -> Option<Image> {
        let key = format!("file:{path}");
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.settle(&key);
        match slots.map.get(&key) {
            Some(Slot::Ready(img)) => Some(img.clone()),
            Some(_) => None,
            None => {
                // the cache wakes the app itself when it has decoded; the size is an SVG's only
                let img = self.cache.file(path, 0.0, 1.0);
                slots.map.insert(key, Slot::Decoding(img));
                None
            }
        }
    }

    /// From the app's `AppSpec::poll` (D1): true once an image it handed out finished decoding (or failed), so the
    /// view re-runs and the placeholder reflows (SP-MD R4).
    pub fn poll(&mut self) -> bool {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let decoding: Vec<String> = slots
            .map
            .iter()
            .filter(|(_, s)| matches!(s, Slot::Decoding(_)))
            .map(|(u, _)| u.clone())
            .collect();
        for url in decoding {
            slots.settle(&url);
        }
        let changed = std::mem::take(&mut slots.dirty);
        self.generation += u64::from(changed);
        changed
    }

    /// Changes whenever `poll` returned true; `gh_markdown` keys its memo on it (SP-MD R4).
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn images() -> Images {
        Images::new(Arc::new(|| {}))
    }

    #[test]
    fn other_urls_are_never_asked() {
        let mut i = images();
        for url in [
            "https://evil.com/a.png",
            "http://github.com/a.png",
            "data:image/png;base64,AA",
        ] {
            assert!(i.get(url).is_none());
        }
        assert!(i.slots.lock().unwrap().map.is_empty());
        assert!(!i.poll());
        assert_eq!(i.generation(), 0);
    }

    #[test]
    fn a_decoded_image_is_handed_out_once_and_polled_once() {
        let mut i = images();
        let url = "https://avatars.githubusercontent.com/u/1";
        // a 1×1 RGBA through the cache stands in for fetched bytes
        let img = i.cache.rgba(1, 1, vec![0u8; 4]);
        img.wait().unwrap();
        i.slots.lock().unwrap().map.insert(url.into(), Slot::Decoding(img));
        assert!(i.poll());
        assert_eq!(i.generation(), 1);
        assert!(i.get(url).is_some());
        assert!(!i.poll());
    }

    #[test]
    fn an_image_signed_anew_is_the_one_already_here() {
        let i = images();
        let url = "https://private-user-images.githubusercontent.com/1/2-a.png";
        let img = i.cache.rgba(1, 1, vec![0u8; 4]);
        img.wait().unwrap();
        i.slots.lock().unwrap().map.insert(url.into(), Slot::Decoding(img));
        assert!(i.get(&format!("{url}?jwt=first")).is_some());
        assert!(i.get(&format!("{url}?jwt=second")).is_some(), "not fetched again");
        assert_eq!(i.slots.lock().unwrap().map.len(), 1);
    }

    #[test]
    fn a_failed_fetch_is_kept_and_polled() {
        let mut i = images();
        let url = "https://avatars.githubusercontent.com/u/2";
        {
            let mut s = i.slots.lock().unwrap();
            s.map.insert(url.into(), Slot::Failed(url.into()));
            s.dirty = true;
        }
        assert!(i.poll());
        assert!(i.get(url).is_none());
        assert!(!i.poll());
    }
}
