//! Project pictures, decoded off the window's thread into handles that are drawn without
//! touching the disk again.

use crate::workshop::sign::Sign;
use iced::widget::image::Handle;
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Enough for a 20 px tile on a 200% screen.
const SMALL: u32 = 40;
/// Enough for the 44 px preview on a 200% screen.
const LARGE: u32 = 96;
const MAX_SIDE: u32 = 4096;
/// How far in from each corner a picture is sampled, as a part of its side. A rounded app icon is
/// opaque there; a logo on a clear ground is not.
const INSET: f32 = 0.15;

/// A picture ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// The file it came from.
    pub path: String,
    /// For tiles up to 24 px.
    pub small: Handle,
    /// For larger tiles.
    pub large: Handle,
    /// Its corners are see-through, so it sits on a white plate.
    pub plate: bool,
    /// It in few and large dots, for the sign of its room in the workshop.
    pub sign: Arc<Sign>,
}

type Seen = HashMap<String, (SystemTime, u64, Picture)>;

/// The picture in the file at `path`, which the caller has confined to its project. The same file
/// gives the same handles until it changes.
pub fn load(path: &str) -> Option<Picture> {
    static SEEN: OnceLock<Mutex<Seen>> = OnceLock::new();
    let metadata = std::fs::metadata(path).ok()?;
    let stamp = (metadata.modified().ok()?, metadata.len());
    let seen = SEEN.get_or_init(Mutex::default);
    let lock = || {
        seen.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((time, length, picture)) = lock().get(path) {
        if (*time, *length) == stamp {
            return Some(picture.clone());
        }
    }
    let large = pixels(Path::new(path))?;
    let small = fitted(&large, SMALL);
    let picture = Picture {
        path: path.to_string(),
        plate: see_through(&large),
        sign: Arc::new(Sign::picture(&large, see_through(&large))),
        small: handle(small),
        large: handle(large),
    };
    lock().insert(path.to_string(), (stamp.0, stamp.1, picture.clone()));
    Some(picture)
}

/// The picture's own width and height, read without decoding its pixels.
pub fn dimensions(path: &Path) -> Option<(f32, f32)> {
    if is_svg(path) {
        let size = vector(path)?.size();
        return Some((size.width(), size.height()));
    }
    let reader = image::ImageReader::open(path).ok()?;
    let (width, height) = reader.with_guessed_format().ok()?.into_dimensions().ok()?;
    Some((width as f32, height as f32))
}

fn is_svg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// An SVG that may hold pictures of its own but never names a file or another computer.
fn vector(path: &Path) -> Option<usvg::Tree> {
    let source = std::fs::read(path).ok()?;
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    for file in crate::ui::fonts::FILES {
        options.fontdb_mut().load_font_data(file.to_vec());
    }
    usvg::Tree::from_data(&source, &options).ok()
}

/// The picture no larger than [`LARGE`] on its longer side.
fn pixels(path: &Path) -> Option<image::RgbaImage> {
    if is_svg(path) {
        return drawn(&vector(path)?);
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let decoded = reader.decode().ok()?.into_rgba8();
    Some(fitted(&decoded, LARGE))
}

fn drawn(tree: &usvg::Tree) -> Option<image::RgbaImage> {
    let size = tree.size();
    let scale = LARGE as f32 / size.width().max(size.height());
    let side = |length: f32| (length * scale).round().max(1.0) as u32;
    let mut canvas = tiny_skia::Pixmap::new(side(size.width()), side(size.height()))?;
    let grow = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(tree, grow, &mut canvas.as_mut());
    let straight = canvas.pixels().iter().flat_map(|pixel| {
        let color = pixel.demultiply();
        [color.red(), color.green(), color.blue(), color.alpha()]
    });
    let (width, height) = (canvas.width(), canvas.height());
    image::RgbaImage::from_raw(width, height, straight.collect())
}

/// `picture` shrunk to `side`; a small one is left as it is.
fn fitted(picture: &image::RgbaImage, side: u32) -> image::RgbaImage {
    let longest = picture.width().max(picture.height());
    if longest <= side {
        return picture.clone();
    }
    let part = |length: u32| (length * side / longest).max(1);
    image::imageops::thumbnail(picture, part(picture.width()), part(picture.height()))
}

fn see_through(picture: &image::RgbaImage) -> bool {
    let (width, height) = picture.dimensions();
    let at = |length: u32, far: bool| {
        let near = (length.saturating_sub(1) as f32 * INSET) as u32;
        if far {
            length.saturating_sub(1) - near
        } else {
            near
        }
    };
    let clear = [(false, false), (true, false), (false, true), (true, true)]
        .into_iter()
        .filter(|&(x, y)| picture.get_pixel(at(width, x), at(height, y)).0[3] < 200)
        .count();
    clear >= 2
}

fn handle(picture: image::RgbaImage) -> Handle {
    let (width, height) = picture.dimensions();
    Handle::from_rgba(width, height, picture.into_raw())
}
