//! Images sent to an agent: files under `paths::images_dir()`, as the message's image blocks (the API's base64
//! source), and back to files from a transcript's blocks.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

/// Where an image waits in a field until it's sent; nothing names it after a restart, so it's cleared at launch.
pub fn pending_dir() -> PathBuf {
    sloppy_core::paths::images_dir().join("pending")
}

/// Images being sent, moved from `pending_dir()` into `dir`, where what they're sent with keeps them. A path
/// elsewhere (already sent, as a retry's or a fork's) is kept, and so is one that can't be moved.
pub fn claim(images: &[String], dir: &Path) -> Vec<String> {
    let pending = pending_dir();
    images
        .iter()
        .map(|image| {
            let from = Path::new(image);
            let (Some(name), true) = (from.file_name(), from.parent() == Some(pending.as_path())) else {
                return image.clone();
            };
            let to = dir.join(name);
            match std::fs::create_dir_all(dir).and_then(|()| std::fs::rename(from, &to)) {
                Ok(()) => to.to_string_lossy().into_owned(),
                Err(_) => image.clone(),
            }
        })
        .collect()
}

/// The media type of an image file the model reads (PNG, JPEG, GIF, WebP), by its extension.
pub fn media_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// An image file as an image block; None when it's gone or not a kind the model reads.
// ponytail: read on the caller's thread; a few MB at most (the field fits them)
pub fn block(path: &Path) -> Option<Value> {
    let media = media_type(path)?;
    let data = STANDARD.encode(std::fs::read(path).ok()?);
    Some(json!({"type": "image", "source": {"type": "base64", "media_type": media, "data": data}}))
}

/// A user message's `content`: the text alone, or the images first (as Claude Code sends a pasted one) and the text
/// after them, left out when blank (the API refuses an empty text block).
pub fn content(text: &str, images: &[impl AsRef<Path>]) -> Value {
    if images.is_empty() {
        return json!(text);
    }
    let mut blocks: Vec<Value> = images.iter().filter_map(|p| block(p.as_ref())).collect();
    if !text.trim().is_empty() {
        blocks.push(json!({"type": "text", "text": text}));
    }
    json!(blocks)
}

/// A transcript's image block kept as a file in `images_dir()`, named by its content so reading the transcript again
/// writes nothing new. None when it isn't a base64 image.
// ponytail: a 64-bit hash names the file; two different images colliding would show one for the other
pub fn keep(block: &Value) -> Option<String> {
    let source = block.get("source")?;
    let ext = match source.get("media_type")?.as_str()? {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => return None,
    };
    let data = source.get("data")?.as_str()?;
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    let dir = sloppy_core::paths::images_dir();
    let path = dir.join(format!("{:016x}.{ext}", h.finish()));
    if !path.exists() {
        let bytes = STANDARD.decode(data).ok()?;
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&path, bytes).ok()?;
    }
    Some(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_go_first_and_blank_text_is_left_out() {
        let dir = std::env::temp_dir().join(format!("sloppy-images-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.png");
        std::fs::write(&png, b"png").unwrap();
        let gone = dir.join("gone.jpg");
        let image = json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "cG5n"}});
        assert_eq!(content("look", &[&png, &gone]), json!([image, {"type": "text", "text": "look"}]));
        assert_eq!(content(" ", &[&png]), json!([image]));
        assert_eq!(content("look", &[] as &[&Path]), json!("look"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_a_pending_image_is_claimed() {
        sloppy_core::init_for_tests();
        let _env = sloppy_core::env::test_lock();
        let pending = pending_dir();
        std::fs::create_dir_all(&pending).unwrap();
        let waiting = pending.join("claim-a.png");
        std::fs::write(&waiting, b"png").unwrap();
        let sent = std::env::temp_dir().join("claim-b.png");
        let dir = std::env::temp_dir().join(format!("sloppy-claim-{}", std::process::id()));
        let images = [waiting.to_string_lossy().into_owned(), sent.to_string_lossy().into_owned()];
        let claimed = claim(&images, &dir);
        assert_eq!(claimed, [dir.join("claim-a.png").to_string_lossy().into_owned(), images[1].clone()]);
        assert!(!waiting.exists());
        assert_eq!(std::fs::read(&claimed[0]).unwrap(), b"png");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_transcripts_image_is_kept_once() {
        sloppy_core::init_for_tests();
        let _env = sloppy_core::env::test_lock();
        let b = json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "cG5n"}});
        let path = keep(&b).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"png");
        assert_eq!(keep(&b).unwrap(), path);
        assert_eq!(keep(&json!({"type": "image", "source": {"type": "url", "url": "x"}})), None);
    }
}
