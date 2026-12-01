//! Images for an agent or a chat: pasted into a field (a screenshot, image files copied in Finder), dropped on its
//! card or picked with its button; saved in `sloppy_ai::images::pending_dir()` and shown over the field until sent,
//! then moved to what they went with (`sloppy_ai::images::claim`) and shown over the message. A press on one
//! opens it in Preview.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune::{ClipboardContent, El, FileDialogOptions, SurfaceFit, Tx, el, row};
use sloppy_core::Error;

use crate::AppState;
use crate::ui::chat::editor::field::Paste;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::{Icon, icon, t};

/// What the model reads (Claude's API: PNG, JPEG, GIF, WebP).
pub const KINDS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// The API takes an image of up to 5 MB as base64, about 3.75 MB of file. A larger one is scaled to `EDGE` on its
/// long side (the API scales anything past 1568 px to that itself), as PNG, or as JPEG when that's still too large.
const MAX_BYTES: usize = 3_750_000;
const EDGE: u32 = 1568;
/// Over the field, and over a message sent with them.
pub const IN_FIELD: f32 = 48.0;
pub const SENT: f32 = 96.0;

/// The field images are added to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Bag {
    /// an agent session's reply, by its id; `""` the new session's
    Agent(String),
    /// a chat's follow-up, by its thread id; `""` a new chat's question
    Chat(String),
}

/// The images waiting in each field, and why the last one couldn't be added.
#[derive(Default)]
pub struct Pending {
    lists: HashMap<Bag, Vec<String>>,
    failure: HashMap<Bag, String>,
    /// the field a file drag is over
    pub over: Option<Bag>,
    /// the image last opened in Preview
    pub opened: Option<String>,
}

impl Pending {
    pub fn of(&self, bag: &Bag) -> &[String] {
        self.lists.get(bag).map_or(&[], Vec::as_slice)
    }

    /// The field's images, taken as its text is on send.
    pub fn take(&mut self, bag: &Bag) -> Vec<String> {
        self.failure.remove(bag);
        self.lists.remove(bag).unwrap_or_default()
    }

    /// Back in the field: the send failed.
    pub fn put_back(&mut self, bag: &Bag, images: Vec<String>) {
        if !images.is_empty() {
            self.lists.insert(bag.clone(), images);
        }
    }

    pub fn add(&mut self, bag: &Bag, images: Vec<String>) {
        self.failure.remove(bag);
        self.lists.entry(bag.clone()).or_default().extend(images);
    }

    /// One taken off the field, file and all.
    pub fn remove(&mut self, bag: &Bag, path: &str) {
        if let Some(list) = self.lists.get_mut(bag) {
            list.retain(|p| p != path);
        }
        let _ = std::fs::remove_file(path);
    }

    pub fn failure(&self, bag: &Bag) -> Option<String> {
        self.failure.get(bag).cloned()
    }

    pub fn fail(&mut self, bag: &Bag, why: String) {
        self.failure.insert(bag.clone(), why);
    }
}

/// An image to keep: PNG bytes from the clipboard, or a file.
enum Source {
    Png(Arc<[u8]>),
    File(PathBuf),
}

fn ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub fn is_image(path: &Path) -> bool {
    KINDS.contains(&ext(path).as_str())
}

/// A paste's images: the files copied when they're all images, else the picture on the clipboard. None: there's no
/// image in it, and it pastes as text.
fn pasted(content: &ClipboardContent) -> Option<Vec<Source>> {
    let files = content.files();
    if !files.is_empty() {
        // Finder puts a copied file's icon beside it as the picture: that's never what's meant
        return files
            .iter()
            .all(|f| is_image(f))
            .then(|| files.iter().cloned().map(Source::File).collect());
    }
    Some(vec![Source::Png(content.image()?.png().into())])
}

/// Keeps `sources` off the UI thread (a large one is scaled), then adds them to `bag`.
fn adding(s: &mut AppState, bag: Bag, sources: Vec<Source>) {
    let work = async move {
        tokio::task::spawn_blocking(move || sources.iter().map(keep).collect::<Result<Vec<_>, String>>())
            .await
            .map_err(|e| Error::msg(e.to_string()))?
            .map_err(Error::msg)
    };
    s.shell.bridge().clone().command(work, move |s, _, r| match r {
        Ok(paths) => s.images.add(&bag, paths),
        Err(e) => s.images.fail(&bag, e.to_string()),
    });
}

/// A field's `on_paste` adding a paste's images to `bag`.
pub fn on_paste(bag: Bag) -> Paste {
    std::rc::Rc::new(move |s: &mut AppState, content: &ClipboardContent, _: &mut Tx| match pasted(content) {
        None => false,
        Some(sources) => {
            adding(s, bag.clone(), sources);
            true
        }
    })
}

/// A composer card taking image files dropped on it, ringed in the accent while a drag of them is over it.
pub fn drop_target(card: El, bag: Bag, over: bool) -> El {
    let th = t();
    let (b1, b2) = (bag.clone(), bag);
    let card = card
        .accepts_extensions(&KINDS)
        .on_drop_files(move |s: &mut AppState, files: &[PathBuf], _: &mut Tx| {
            adding(s, b1.clone(), files.iter().cloned().map(Source::File).collect());
        })
        .on_drop_hover(move |s: &mut AppState, on: bool, _: &mut Tx| {
            s.images.over = if on { Some(b2.clone()) } else { s.images.over.take().filter(|b| *b != b2) };
        });
    if over { card.border(1.0, th.accent) } else { card }
}

/// The field's "Add an image" button, a file picker; a round 24 pt one, as the pickers beside it.
pub fn add_button(key: &str, bag: Bag) -> El {
    let th = t();
    el().key(format!("{key}/add-image"))
        .size(24.0, 24.0)
        .center()
        .radius(th.radius(Radius::Full))
        .role("button")
        .focusable(true)
        .hover_group()
        .hover(th.subtle)
        .label("Add an image")
        .help("Add an image  (or paste or drop one)")
        .on_press_tx(move |_: &mut AppState, tx: &mut Tx| {
            let bag = bag.clone();
            let options = FileDialogOptions {
                title: "Add an image".into(),
                ..Default::default()
            }
            .filter("Images", &KINDS);
            tx.open_file(options, move |s: &mut AppState, answer, _: &mut Tx| match answer {
                Ok(Some(path)) => adding(s, bag, vec![Source::File(path)]),
                Ok(None) => {}
                Err(e) => s.images.fail(&bag, e.to_string()),
            });
        })
        .child(icon(Icon::Attach, 14.0, th.muted).group_color(th.fg))
}

/// A new file in `pending_dir()`, scaled down first when too large to send.
fn keep(source: &Source) -> Result<String, String> {
    let (bytes, ext) = match source {
        Source::Png(png) => (png.to_vec(), "png".to_string()),
        Source::File(path) => {
            let bytes = std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
            (bytes, ext(path))
        }
    };
    let (bytes, ext) = if bytes.len() > MAX_BYTES { fit(&bytes)? } else { (bytes, ext) };
    let dir = sloppy_ai::images::pending_dir();
    let path = dir.join(format!("{}.{ext}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, &bytes))
        .map_err(|e| format!("Couldn't keep the image: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Scaled to `EDGE` on its long side, as PNG, else as JPEG when the PNG is still too large.
fn fit(bytes: &[u8]) -> Result<(Vec<u8>, String), String> {
    let failed = |e: image::ImageError| format!("The image is too large to send, and couldn't be scaled: {e}");
    let img = image::load_from_memory(bytes).map_err(failed)?;
    let img = img.resize(EDGE, EDGE, image::imageops::FilterType::Triangle);
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).map_err(failed)?;
    if png.get_ref().len() <= MAX_BYTES {
        return Ok((png.into_inner(), "png".into()));
    }
    let mut jpg = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img.to_rgb8())
        .write_to(&mut jpg, image::ImageFormat::Jpeg)
        .map_err(failed)?;
    Ok((jpg.into_inner(), "jpg".into()))
}

/// The image at `path`, `h` tall and as wide as it is (between 2:3 and 5:2), cropped past that; a `subtle` tile
/// while it decodes or when it's gone. A press opens it in Preview.
pub fn thumb(s: &AppState, key: &str, path: &str, h: f32) -> El {
    let th = t();
    let radius = th.radius(Radius::Md);
    let img = s.pr.images.as_ref().and_then(|i| i.file(path));
    let w = img
        .as_ref()
        .and_then(rune::Image::size)
        .map_or(h, |[iw, ih]| (h * iw as f32 / ih.max(1) as f32).clamp(h * 2.0 / 3.0, h * 2.5));
    let open = path.to_string();
    let mut tile = el()
        .key(key.to_string())
        .size(w, h)
        .radius(radius)
        .fill(th.subtle)
        .role("button")
        .focusable(true)
        .label("Open the image")
        .help("Open in Preview")
        .on_press(move |s: &mut AppState| reveal(s, &open));
    if let Some(img) = &img {
        tile = tile.pixels_fit(img.pixels(), SurfaceFit::Fill);
    }
    // a hairline over the picture: a border is painted under what fills
    tile.child(
        el().absolute(0.0, 0.0)
            .size(w, h)
            .radius(radius)
            .border(1.0, alpha(th.fg, 12.0)),
    )
}

/// The image in the app the system opens it with (Preview). Rune opens only http(s) and mailto links.
fn reveal(s: &mut AppState, path: &str) {
    s.images.opened = Some(path.to_string());
    if !sloppy_core::env::testing() && !sloppy_core::fixtures::enabled() {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
}

fn name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The field's images over it, each with its × (always shown: the field is used from the keyboard). Keyed by file,
/// so removing one moves the rest rather than rebuilding them.
pub fn strip(s: &AppState, key: &str, bag: &Bag) -> Option<El> {
    let th = t();
    let paths = s.images.of(bag);
    if paths.is_empty() {
        return None;
    }
    let items = paths.iter().map(|path| {
        let at = format!("{key}/images/{}", name(path));
        let (gone, owner) = (path.clone(), bag.clone());
        let remove = el()
            .key(format!("{at}/remove"))
            .pin(None, Some(3.0), Some(3.0), None)
            .size(18.0, 18.0)
            .center()
            .radius(9.0)
            .fill(th.surface)
            .border(1.0, th.line)
            .role("button")
            .focusable(true)
            .hover_group()
            .label("Remove the image")
            .help("Remove the image")
            .on_press(move |s: &mut AppState| s.images.remove(&owner, &gone))
            .child(icon(Icon::Close, 10.0, th.muted).group_color(th.fg));
        el().key(at.clone()).child(thumb(s, &format!("{at}/open"), path, IN_FIELD)).child(remove)
    });
    Some(row().key(format!("{key}/images")).w_full().flex_wrap().gap(6.0).pb(8.0).children(items))
}

/// The images a message was sent with, over it at the right, wrapping within the message's width.
pub fn sent(s: &AppState, paths: &[String]) -> Option<El> {
    if paths.is_empty() {
        return None;
    }
    let items = paths
        .iter()
        .map(|p| thumb(s, &format!("user-message/image/{}", name(p)), p, SENT));
    Some(row().key("user-message/images").max_w(SENT * 2.5 * 3.0 + 12.0).flex_wrap().justify_end().gap(6.0).children(items))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, noise: bool) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, y| {
            let v = if noise { (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) as u8 } else { (x % 256) as u8 };
            image::Rgba([v, v.wrapping_mul(3), (y % 256) as u8, 255])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_large_image_is_scaled_to_send() {
        let (fitted, ext) = fit(&png(3000, 1000, false)).unwrap();
        let fitted = image::load_from_memory(&fitted).unwrap();
        assert_eq!((fitted.width(), fitted.height(), ext.as_str()), (EDGE, 523, "png"));
    }

    #[test]
    fn one_still_too_large_as_png_goes_as_jpeg() {
        let (fitted, ext) = fit(&png(4000, 4000, true)).unwrap();
        assert_eq!(ext, "jpg");
        assert!(fitted.len() <= MAX_BYTES, "{}", fitted.len());
        let img = image::load_from_memory(&fitted).unwrap();
        assert_eq!((img.width(), img.height()), (EDGE, EDGE));
    }

    #[test]
    fn only_images_are_taken_from_copied_files() {
        assert!(is_image(Path::new("/a/Shot.PNG")));
        assert!(is_image(Path::new("/a/b.jpeg")));
        assert!(!is_image(Path::new("/a/notes.pdf")));
        assert!(!is_image(Path::new("/a/png")));
        let files = |paths: &[&str]| ClipboardContent::new("names").with_files(paths.iter().map(PathBuf::from));
        assert!(pasted(&files(&["/a/x.png", "/a/y.jpg"])).is_some_and(|s| s.len() == 2));
        assert!(pasted(&files(&["/a/x.png", "/a/notes.pdf"])).is_none(), "pastes as text");
        assert!(pasted(&ClipboardContent::new("text")).is_none());
    }
}
