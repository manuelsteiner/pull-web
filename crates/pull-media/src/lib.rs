//! Bag images: check and decode uploads, fit the hub's cutout into its slot,
//! make thumbnails, and keep files on disk by their SHA-256.
#![forbid(unsafe_code)]

use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};

use image::{DynamicImage, GenericImageView, ImageFormat, ImageReader, imageops::FilterType};
use sha2::{Digest, Sha256};

/// The hub's ready-screen slot (`core::bag::{MAX_W, MAX_H}`, hub-api.md).
pub const HUB_W: u32 = 132;
pub const HUB_H: u32 = 112;
/// Largest upload (as in PocketBase).
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Largest decoded image, to keep memory bounded.
const MAX_PIXELS: u64 = 40_000_000;
/// A cutout's bag should be at least this many pixels on its long side to
/// stay sharp on the bean pages (the app's own cutouts are 400 px tall).
pub const CUTOUT_MIN: u32 = 400;

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("The image is larger than 10 MB.")]
    TooLarge,
    #[error("Only JPEG, PNG and WebP images are accepted.")]
    Unsupported,
    #[error("The cutout must be a PNG or WebP with a transparent background.")]
    CutoutFormat,
    #[error("The image could not be read.")]
    Corrupt,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// What an upload turned out to be.
#[derive(Debug, Clone)]
pub struct Checked {
    pub sha256: String,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub transparent: bool,
    /// A cutout whose bag is smaller than [`CUTOUT_MIN`] on its long side:
    /// kept as it came, since cropping it would only show it blown up.
    pub small: bool,
}

/// Variants derived from an original, cached on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// The cutout fitted into 132 x 112, never upscaled, PNG (what the hub decodes).
    Hub,
    /// Square crop, 400 px, JPEG (photos) or PNG (cutouts).
    Thumb,
    /// Fitted into 1600 px, JPEG or PNG.
    Large,
}

impl Variant {
    pub fn parse(s: &str) -> Option<Variant> {
        match s {
            "hub" => Some(Variant::Hub),
            "thumb" => Some(Variant::Thumb),
            "large" => Some(Variant::Large),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Variant::Hub => "hub",
            Variant::Thumb => "thumb",
            Variant::Large => "large",
        }
    }
}

/// Files under `root`: originals at `aa/bb/<sha>`, variants in `cache/`.
#[derive(Debug, Clone)]
pub struct Files {
    root: PathBuf,
}

fn sniff(data: &[u8]) -> Option<(ImageFormat, &'static str)> {
    match image::guess_format(data).ok()? {
        ImageFormat::Jpeg => Some((ImageFormat::Jpeg, "image/jpeg")),
        ImageFormat::Png => Some((ImageFormat::Png, "image/png")),
        ImageFormat::WebP => Some((ImageFormat::WebP, "image/webp")),
        _ => None,
    }
}

fn decode(data: &[u8], format: ImageFormat) -> Result<DynamicImage, MediaError> {
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    reader.limits(limits);
    let (w, h) = reader.into_dimensions().map_err(|_| MediaError::Corrupt)?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(MediaError::TooLarge);
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4 + 64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|_| MediaError::Corrupt)
}

fn has_transparency(img: &DynamicImage) -> bool {
    img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p.0[3] < 250)
}

fn encode(img: &DynamicImage, png: bool) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    if png {
        let _ = img.write_to(&mut out, ImageFormat::Png);
    } else {
        let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
        let _ = enc.encode_image(&rgb);
    }
    out.into_inner()
}

/// The box around a cutout's visible pixels (alpha above 8), or None when
/// nothing is visible.
fn visible_box(img: &DynamicImage) -> Option<(u32, u32, u32, u32)> {
    let rgba = img.to_rgba8();
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in rgba.enumerate_pixels() {
        if p.0[3] > 8 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    (x0 <= x1).then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

/// A cutout with its empty margins cropped off, leaving 1% around the bag,
/// so a shop image with a wide transparent frame fills the slot like the
/// others. Nothing is scaled. None when the margins are already narrow
/// (the image stays byte for byte) or nothing is visible. The second value
/// says the bag is under [`CUTOUT_MIN`] on its long side; such an image is
/// never cropped.
pub fn trim_cutout(img: &DynamicImage) -> (Option<DynamicImage>, bool) {
    let (w, h) = img.dimensions();
    let Some((x, y, bw, bh)) = visible_box(img) else {
        return (None, false);
    };
    if bw.max(bh) < CUTOUT_MIN {
        return (None, true);
    }
    let pad = (bw.max(bh) / 100).max(2);
    let (x0, y0) = (x.saturating_sub(pad), y.saturating_sub(pad));
    let (x1, y1) = ((x + bw + pad).min(w), (y + bh + pad).min(h));
    let (cw, ch) = (x1 - x0, y1 - y0);
    // Less than 3% off each side: not worth re-encoding.
    if cw * 100 >= w * 94 && ch * 100 >= h * 94 {
        return (None, false);
    }
    (Some(img.crop_imm(x0, y0, cw, ch)), false)
}

/// Fit inside `w` x `h`, never upscaling.
pub fn fit(img: &DynamicImage, w: u32, h: u32) -> DynamicImage {
    let (iw, ih) = img.dimensions();
    if iw <= w && ih <= h {
        return img.clone();
    }
    img.resize(w, h, FilterType::Lanczos3)
}

impl Files {
    pub fn new(root: impl Into<PathBuf>) -> Files {
        Files { root: root.into() }
    }

    fn original_path(&self, sha: &str) -> PathBuf {
        self.root.join(&sha[0..2]).join(&sha[2..4]).join(sha)
    }

    fn variant_path(&self, sha: &str, v: Variant) -> PathBuf {
        self.root.join("cache").join(sha).join(v.name())
    }

    /// Check an upload and store the original. A cutout must be PNG or WebP.
    pub fn store(&self, data: &[u8], cutout: bool) -> Result<Checked, MediaError> {
        if data.len() > MAX_BYTES {
            return Err(MediaError::TooLarge);
        }
        let (format, mime) = sniff(data).ok_or(MediaError::Unsupported)?;
        if cutout && format == ImageFormat::Jpeg {
            return Err(MediaError::CutoutFormat);
        }
        let mut img = decode(data, format)?;
        let mut mime = mime;
        let mut small = false;
        let trimmed;
        let mut data = data;
        if cutout && has_transparency(&img) {
            let (t, s) = trim_cutout(&img);
            small = s;
            if let Some(t) = t {
                trimmed = encode(&t, true);
                data = &trimmed;
                mime = "image/png";
                img = t;
            }
        }
        let sha = hex::encode(Sha256::digest(data));
        let path = self.original_path(&sha);
        if !path.exists() {
            fs::create_dir_all(path.parent().expect("has parent"))?;
            let tmp = path.with_extension("tmp");
            fs::File::create(&tmp)?.write_all(data)?;
            fs::rename(&tmp, &path)?;
        }
        let (width, height) = img.dimensions();
        Ok(Checked { sha256: sha, mime, width, height, transparent: has_transparency(&img), small })
    }

    /// The original bytes.
    pub fn original(&self, sha: &str) -> Result<Vec<u8>, MediaError> {
        Ok(fs::read(self.original_path(sha))?)
    }

    /// A variant's bytes and content type, made and cached on first use.
    pub fn variant(&self, sha: &str, v: Variant, keep_alpha: bool) -> Result<(Vec<u8>, &'static str), MediaError> {
        let png = keep_alpha || v == Variant::Hub;
        let mime = if png { "image/png" } else { "image/jpeg" };
        let path = self.variant_path(sha, v);
        if let Ok(b) = fs::read(&path) {
            return Ok((b, mime));
        }
        let data = self.original(sha)?;
        let (format, _) = sniff(&data).ok_or(MediaError::Unsupported)?;
        let img = decode(&data, format)?;
        let out = match v {
            Variant::Hub => fit(&img, HUB_W, HUB_H),
            Variant::Thumb => img.resize_to_fill(400, 400, FilterType::Lanczos3),
            Variant::Large => fit(&img, 1600, 1600),
        };
        let bytes = encode(&out, png);
        fs::create_dir_all(path.parent().expect("has parent"))?;
        let tmp = path.with_extension("tmp");
        fs::File::create(&tmp)?.write_all(&bytes)?;
        fs::rename(&tmp, &path)?;
        Ok((bytes, mime))
    }

    /// Remove an original and its variants (when no image uses it any more).
    pub fn remove(&self, sha: &str) {
        let _ = fs::remove_file(self.original_path(sha));
        let _ = fs::remove_dir_all(self.root.join("cache").join(sha));
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 120, 220, alpha]));
        encode(&DynamicImage::ImageRgba8(img), true)
    }

    fn tmp() -> Files {
        let dir = std::env::temp_dir().join(format!("pull-media-{}", std::process::id()));
        Files::new(dir.join(format!("{:?}", std::thread::current().id()).replace(['(', ')'], "")))
    }

    #[test]
    fn hub_variant_fits_the_slot_and_the_hub_decodes_it() {
        let f = tmp();
        let c = f.store(&png(400, 600, 0), true).unwrap();
        assert!(c.transparent);
        let (bytes, mime) = f.variant(&c.sha256, Variant::Hub, true).unwrap();
        assert_eq!(mime, "image/png");
        let bag = pull_core::bag::decode_png(&bytes).expect("the hub decodes it");
        assert!(u32::from(bag.w) <= HUB_W && u32::from(bag.h) == HUB_H, "{}x{}", bag.w, bag.h);
        // Small images are not upscaled.
        let c = f.store(&png(50, 50, 255), true).unwrap();
        assert!(!c.transparent);
        let (bytes, _) = f.variant(&c.sha256, Variant::Hub, true).unwrap();
        let bag = pull_core::bag::decode_png(&bytes).unwrap();
        assert_eq!((bag.w, bag.h), (50, 50));
    }

    #[test]
    fn refuses_what_it_should() {
        let f = tmp();
        assert!(matches!(f.store(b"not an image", false), Err(MediaError::Unsupported)));
        let jpeg = encode(&DynamicImage::ImageRgb8(image::RgbImage::new(10, 10)), false);
        assert!(f.store(&jpeg, false).is_ok());
        assert!(matches!(f.store(&jpeg, true), Err(MediaError::CutoutFormat)));
    }

    /// A bag of `bw` x `bh` at (x, y) on a transparent `w` x `h` canvas.
    fn framed(w: u32, h: u32, x: u32, y: u32, bw: u32, bh: u32) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, h);
        for py in y..y + bh {
            for px in x..x + bw {
                img.put_pixel(px, py, image::Rgba([60, 50, 40, 255]));
            }
        }
        encode(&DynamicImage::ImageRgba8(img), true)
    }

    #[test]
    fn a_cutout_loses_its_empty_frame() {
        let f = tmp();
        // The Hallstatt case: a 460 x 720 bag in a 1200 x 900 frame.
        let c = f.store(&framed(1200, 900, 370, 90, 460, 720), true).unwrap();
        assert_eq!((c.width, c.height), (460 + 14, 720 + 14)); // 7 px (1%) around
        assert!(!c.small);
        let stored = f.original(&c.sha256).unwrap();
        assert_eq!(visible_box(&image::load_from_memory(&stored).unwrap()), Some((7, 7, 460, 720)));
    }

    #[test]
    fn a_tight_cutout_stays_byte_for_byte() {
        let f = tmp();
        let data = framed(260, 400, 4, 0, 252, 400);
        let c = f.store(&data, true).unwrap();
        assert_eq!(c.sha256, hex::encode(Sha256::digest(&data)));
        assert_eq!((c.width, c.height), (260, 400));
    }

    #[test]
    fn a_small_bag_is_kept_and_flagged() {
        let f = tmp();
        let c = f.store(&framed(1200, 900, 500, 300, 150, 250), true).unwrap();
        assert_eq!((c.width, c.height), (1200, 900));
        assert!(c.small);
    }

    #[test]
    fn photos_are_never_cropped() {
        let f = tmp();
        let c = f.store(&framed(1200, 900, 370, 90, 460, 720), false).unwrap();
        assert_eq!((c.width, c.height), (1200, 900));
    }
}
