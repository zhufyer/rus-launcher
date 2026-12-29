//! Pictures: the posters and icons built into the binary, remote icons and
//! screenshots from Modrinth, and skins. Decoding happens on worker threads
//! (a poster is a 1400 px JPEG), so the first frame never stalls; a card
//! shows a skeleton until its picture is ready.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use include_dir::{include_dir, Dir};

static BUNDLED: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets/launcher");

const MAX_WORKERS: usize = 4;

#[derive(Clone)]
enum Source {
    Bundled(&'static [u8]),
    Remote(String),
}

enum Slot {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct Textures {
    slots: HashMap<String, Slot>,
    queue: VecDeque<(String, Source, u32)>,
    running: usize,
    tx: Sender<(String, Option<ColorImage>)>,
    rx: Receiver<(String, Option<ColorImage>)>,
    cache: rus_core::cache::Cache,
}

pub fn decode(bytes: &[u8], max: u32) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > max || image.height() > max {
        image.resize(max, max, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

impl Textures {
    pub fn new(cache: rus_core::cache::Cache) -> Self {
        let (tx, rx) = channel();
        Self { slots: HashMap::new(), queue: VecDeque::new(), running: 0, tx, rx, cache }
    }

    #[cfg(test)]
    pub fn has_bundled(path: &str) -> bool {
        BUNDLED.get_file(path).is_some()
    }

    pub fn bundled_bytes(path: &str) -> Option<&'static [u8]> {
        BUNDLED.get_file(path).map(|f| f.contents())
    }

    /// Moves finished decodes into textures and starts queued work.
    pub fn pump(&mut self, ctx: &Context) -> bool {
        let mut changed = false;
        while let Ok((key, image)) = self.rx.try_recv() {
            self.running = self.running.saturating_sub(1);
            changed = true;
            let slot = match image {
                Some(image) => Slot::Ready(ctx.load_texture(&key, image, TextureOptions::LINEAR)),
                None => Slot::Failed,
            };
            self.slots.insert(key, slot);
        }
        while self.running < MAX_WORKERS {
            let Some((key, source, max)) = self.queue.pop_front() else { break };
            self.running += 1;
            let tx = self.tx.clone();
            let cache = self.cache.clone();
            let waker = ctx.clone();
            let spawned = std::thread::Builder::new().name("rus-image".into()).spawn(move || {
                let bytes = match &source {
                    Source::Bundled(bytes) => Some(bytes.to_vec()),
                    Source::Remote(url) => cache
                        .bytes_or("images", url, Duration::from_secs(7 * 86_400), || {
                            rus_core::http::get_bytes_limited(url, 12 << 20)
                        })
                        .ok(),
                };
                let image = bytes.and_then(|b| decode(&b, max));
                let _ = tx.send((key, image));
                waker.request_repaint();
            });
            if spawned.is_err() {
                self.running = self.running.saturating_sub(1);
            }
        }
        changed
    }

    pub fn loading(&self) -> bool {
        self.running > 0 || !self.queue.is_empty()
    }

    fn request(&mut self, key: &str, source: Source, max: u32) -> Option<TextureHandle> {
        match self.slots.get(key) {
            Some(Slot::Ready(texture)) => Some(texture.clone()),
            Some(Slot::Loading) | Some(Slot::Failed) => None,
            None => {
                self.slots.insert(key.to_string(), Slot::Loading);
                self.queue.push_back((key.to_string(), source, max));
                None
            }
        }
    }

    /// True once a request failed for good (shows the fallback, not a skeleton).
    pub fn failed(&self, key: &str) -> bool {
        matches!(self.slots.get(key), Some(Slot::Failed))
    }

    /// A bundled picture: "posters/26.3_cushion.jpg", "icons/...", "brand/mark.png".
    pub fn bundled(&mut self, path: &str) -> Option<TextureHandle> {
        let max = if path.starts_with("posters/") {
            1280
        } else if path.starts_with("icons/") {
            128
        } else {
            512
        };
        let Some(bytes) = Self::bundled_bytes(path) else {
            self.slots.entry(path.to_string()).or_insert(Slot::Failed);
            return None;
        };
        self.request(path, Source::Bundled(bytes), max)
    }

    /// A picture from the web (Modrinth icons, gallery shots), cached on disk.
    pub fn remote(&mut self, url: &str, max: u32) -> Option<TextureHandle> {
        if url.is_empty() || !url.starts_with("https://") {
            return None;
        }
        self.request(url, Source::Remote(url.to_string()), max)
    }

    /// A local image file (custom covers).
    pub fn file(&mut self, ctx: &Context, path: &str) -> Option<TextureHandle> {
        if path.starts_with("https://") {
            return self.remote(path, 1280);
        }
        if let Some(Slot::Ready(t)) = self.slots.get(path) {
            return Some(t.clone());
        }
        if self.slots.contains_key(path) {
            return None;
        }
        let image = std::fs::read(rus_core::paths::expand(path)).ok().and_then(|b| decode(&b, 1280));
        let slot = match image {
            Some(image) => Slot::Ready(ctx.load_texture(path, image, TextureOptions::LINEAR)),
            None => Slot::Failed,
        };
        let out = match &slot {
            Slot::Ready(t) => Some(t.clone()),
            _ => None,
        };
        self.slots.insert(path.to_string(), slot);
        out
    }

    /// Stores a ready image under `key` (skins), replacing an older one.
    pub fn put(&mut self, ctx: &Context, key: &str, image: ColorImage, nearest: bool) -> TextureHandle {
        let options = if nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        let texture = ctx.load_texture(key, image, options);
        self.slots.insert(key.to_string(), Slot::Ready(texture.clone()));
        texture
    }

    pub fn get(&self, key: &str) -> Option<TextureHandle> {
        match self.slots.get(key) {
            Some(Slot::Ready(t)) => Some(t.clone()),
            _ => None,
        }
    }

    pub fn forget(&mut self, key: &str) {
        self.slots.remove(key);
    }
}

/* ---------------------------------------------------------------- skins */

/// A view of a skin: the face (with the hat layer) and the whole body from
/// the front or the back, assembled from the 64×64 texture.
pub struct SkinViews {
    pub face: ColorImage,
    pub front: ColorImage,
    pub back: ColorImage,
}

fn blit(
    src: &image::RgbaImage,
    dst: &mut image::RgbaImage,
    sx: u32,
    sy: u32,
    w: u32,
    h: u32,
    dx: u32,
    dy: u32,
    flip: bool,
) {
    for y in 0..h {
        for x in 0..w {
            let fx = if flip { w - 1 - x } else { x };
            if sx + fx >= src.width() || sy + y >= src.height() {
                continue;
            }
            let p = *src.get_pixel(sx + fx, sy + y);
            if p[3] == 0 {
                continue;
            }
            if dx + x < dst.width() && dy + y < dst.height() {
                dst.put_pixel(dx + x, dy + y, p);
            }
        }
    }
}

/// Builds the face and body views. `slim` uses the 3-pixel arms.
pub fn skin_views(bytes: &[u8], slim: bool) -> Option<SkinViews> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    // HD skins: bring them to 64 wide first
    let image = if image.width() > 64 {
        let h = image.height() * 64 / image.width();
        image::imageops::resize(&image, 64, h, image::imageops::FilterType::Nearest)
    } else {
        image
    };
    let legacy = image.height() == 32;
    let mut image = image;
    if legacy {
        // the game's "Notch hack": an old 64x32 skin whose hat layer has no
        // see-through pixel at all draws no hat (many fill it with black)
        let opaque = (0..16).all(|y| (32..64).all(|x| image.get_pixel(x, y)[3] == 255));
        if opaque {
            for y in 0..16 {
                for x in 32..64 {
                    image.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
                }
            }
        }
    }
    let arm = if slim { 3 } else { 4 };

    let mut face = image::RgbaImage::new(8, 8);
    blit(&image, &mut face, 8, 8, 8, 8, 0, 0, false);
    blit(&image, &mut face, 40, 8, 8, 8, 0, 0, false);

    // front: 16 wide, 32 tall
    let mut front = image::RgbaImage::new(16, 32);
    blit(&image, &mut front, 8, 8, 8, 8, 4, 0, false); // head
    blit(&image, &mut front, 20, 20, 8, 12, 4, 8, false); // body
    blit(&image, &mut front, 44, 20, arm, 12, 4 - arm, 8, false); // right arm
    if legacy {
        blit(&image, &mut front, 44, 20, arm, 12, 12, 8, true);
        blit(&image, &mut front, 4, 20, 4, 12, 8, 20, true);
    } else {
        blit(&image, &mut front, 36, 52, arm, 12, 12, 8, false); // left arm
        blit(&image, &mut front, 20, 52, 4, 12, 8, 20, false); // left leg
    }
    blit(&image, &mut front, 4, 20, 4, 12, 4, 20, false); // right leg
                                                          // overlays
    blit(&image, &mut front, 40, 8, 8, 8, 4, 0, false);
    if !legacy {
        blit(&image, &mut front, 20, 36, 8, 12, 4, 8, false);
        blit(&image, &mut front, 44, 36, arm, 12, 4 - arm, 8, false);
        blit(&image, &mut front, 52, 52, arm, 12, 12, 8, false);
        blit(&image, &mut front, 4, 36, 4, 12, 4, 20, false);
        blit(&image, &mut front, 4, 52, 4, 12, 8, 20, false);
    }

    // back
    let mut back = image::RgbaImage::new(16, 32);
    blit(&image, &mut back, 24, 8, 8, 8, 4, 0, false);
    blit(&image, &mut back, 32, 20, 8, 12, 4, 8, false);
    let back_arm_x = 44 + arm + 4;
    blit(&image, &mut back, back_arm_x, 20, arm, 12, 12, 8, false);
    if legacy {
        blit(&image, &mut back, back_arm_x, 20, arm, 12, 4 - arm, 8, true);
        blit(&image, &mut back, 12, 20, 4, 12, 4, 20, true);
    } else {
        blit(&image, &mut back, 36 + arm + 4, 52, arm, 12, 4 - arm, 8, false);
        blit(&image, &mut back, 28, 52, 4, 12, 4, 20, false);
    }
    blit(&image, &mut back, 12, 20, 4, 12, 8, 20, false);
    blit(&image, &mut back, 56, 8, 8, 8, 4, 0, false);

    let to_color = |img: image::RgbaImage| {
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
    };
    Some(SkinViews { face: to_color(face), front: to_color(front), back: to_color(back) })
}

/// The outside of a cape (what everyone behind the player sees), 10×16 texels
/// (40×64 pixels on a 4x HD cape),
/// from a cape texture of any accepted size.
pub fn cape_outer(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let scale = (image.width() / 64).max(1);
    if image.width() < 64 || image.height() < 32 {
        return None;
    }
    // HD capes keep their detail (the texture is drawn with nearest filtering)
    let outer = image::imageops::crop_imm(&image, scale, scale, 10 * scale, 16 * scale).to_image();
    let size = [10 * scale as usize, 16 * scale as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, outer.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_icons_are_bundled() {
        for name in ["elyby", "tlauncher", "horizon"] {
            let bytes = Textures::bundled_bytes(&format!("brand/accounts/{name}.png")).expect(name);
            let image = image::load_from_memory(bytes).unwrap();
            assert_eq!((image.width(), image.height()), (64, 64), "{name}");
            assert!(image.color().has_alpha(), "{name} is transparent around the edges");
        }
    }

    #[test]
    fn cape_outer_crops_any_size() {
        for (w, h) in [(64u32, 32u32), (128, 64)] {
            let mut img = image::RgbaImage::new(w, h);
            let s = w / 64;
            // one texel of the outside face, which is s×s pixels on an HD cape
            for y in s..2 * s {
                for x in s..2 * s {
                    img.put_pixel(x, y, image::Rgba([1, 2, 3, 255]));
                }
            }
            let mut png = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            let outer = cape_outer(&png).unwrap();
            assert_eq!(outer.size, [10 * s as usize, 16 * s as usize]);
            assert_eq!(outer.pixels[0], egui::Color32::from_rgb(1, 2, 3));
        }
        assert!(cape_outer(b"nope").is_none());
    }

    #[test]
    fn decodes_bundled_assets() {
        let bytes = Textures::bundled_bytes("icons/26.3_cushion.png").expect("bundled icon");
        let image = decode(bytes, 64).unwrap();
        assert!(image.size[0] <= 64);
        assert!(Textures::has_bundled("posters/1.21_mace.jpg"));
        assert!(Textures::has_bundled("brand/mark.png"));
        // every art entry has its poster and icon
        for art in rus_core::versions::ART {
            assert!(Textures::has_bundled(&format!("posters/{}.jpg", art.file)), "{}", art.file);
            assert!(Textures::has_bundled(&format!("icons/{}.png", art.file)), "{}", art.file);
        }
    }

    #[test]
    fn skin_views_have_the_right_size() {
        let mut png = Vec::new();
        let mut img = image::RgbaImage::new(64, 64);
        img.put_pixel(9, 9, image::Rgba([255, 0, 0, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let views = skin_views(&png, false).unwrap();
        assert_eq!(views.face.size, [8, 8]);
        assert_eq!(views.front.size, [16, 32]);
        assert_eq!(views.face.pixels[9], egui::Color32::from_rgb(255, 0, 0));
        assert!(skin_views(b"nope", false).is_none());
    }

    #[test]
    fn legacy_skin_with_a_solid_hat_shows_the_face() {
        let mut img = image::RgbaImage::from_pixel(64, 32, image::Rgba([0, 0, 0, 255]));
        img.put_pixel(9, 9, image::Rgba([200, 150, 120, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let views = skin_views(&png, false).unwrap();
        assert_eq!(views.face.pixels[9], egui::Color32::from_rgb(200, 150, 120));
    }
}
