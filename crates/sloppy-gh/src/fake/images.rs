//! owner: D7-WP0 (skeleton; INT after W1) — 04 §4 backend fakes: `sloppy_gh::images` with no network

use sloppy_core::{Error, Result};

/// https + github.com | *.githubusercontent.com
pub fn from_github(src: &str) -> bool {
    let host = src
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next());
    host.is_some_and(|h| h == "github.com" || h.ends_with(".githubusercontent.com"))
}

/// Never fetches: every image fails, so avatars stay blank circles.
pub async fn fetch_image(url: &str) -> Result<Vec<u8>> {
    Err(Error::NotFound(format!("{url} isn't fetched in the fake")))
}
