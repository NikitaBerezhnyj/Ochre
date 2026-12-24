//! Pictures imported into a project, kept as PNG and decoded once.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage, imageops};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Error;

/// The longest side a picture keeps; larger ones are scaled down on import.
const MAX_SIDE: u32 = 1024;

/// A picture that stickers and repeating fills show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    pub name: String,
    pub image: PictureImage,
}

/// The pixels of a picture. Cheap to clone, as every undo step holds the project.
#[derive(Clone)]
pub struct PictureImage(Arc<Decoded>);

struct Decoded {
    /// The PNG in base64, as the project file holds it.
    png: String,
    hash: u64,
    /// The picture, then halves of it down to a single pixel.
    levels: Vec<RgbaImage>,
}

impl PictureImage {
    /// Reads the content of a PNG or JPEG file.
    pub(crate) fn import(file: &[u8]) -> Result<Self, Error> {
        let mut image = decode(file)?;
        let (width, height) = image.dimensions();
        let longest = width.max(height);
        if longest > MAX_SIDE {
            let [w, h] = [width, height].map(|side| (side * MAX_SIDE / longest).max(1));
            // Scaled with the colour weighed by its cover, or clear pixels would darken edges.
            premultiply(&mut image);
            image = imageops::resize(&image, w, h, imageops::FilterType::Triangle);
            unpremultiply(&mut image);
        }
        let mut png = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .map_err(|e| Error::new(format!("cannot store the picture: {e}")))?;
        Ok(Self::new(STANDARD.encode(png), image))
    }

    fn new(png: String, image: RgbaImage) -> Self {
        let mut hasher = DefaultHasher::new();
        png.hash(&mut hasher);
        let mut levels = vec![image];
        while let Some(last) = levels.last()
            && last.dimensions() != (1, 1)
        {
            levels.push(half(last));
        }
        Self(Arc::new(Decoded {
            png,
            hash: hasher.finish(),
            levels,
        }))
    }

    pub fn width(&self) -> u32 {
        self.0.levels[0].width()
    }

    pub fn height(&self) -> u32 {
        self.0.levels[0].height()
    }

    /// The version of the picture that has about one pixel per `step` pixels of the whole.
    pub(crate) fn level(&self, step: f32) -> &RgbaImage {
        let level = step.max(1.0).log2().floor() as usize;
        &self.0.levels[level.min(self.0.levels.len() - 1)]
    }
}

impl PartialEq for PictureImage {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.png == other.0.png
    }
}

/// Names the content, so that it can stand in for it in a cache key.
impl std::fmt::Debug for PictureImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}x{} picture {:x}",
            self.width(),
            self.height(),
            self.0.hash
        )
    }
}

impl Serialize for PictureImage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.png)
    }
}

impl<'de> Deserialize<'de> for PictureImage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let png = String::deserialize(deserializer)?;
        let file = STANDARD.decode(&png).map_err(D::Error::custom)?;
        let image = decode(&file).map_err(D::Error::custom)?;
        Ok(Self::new(png, image))
    }
}

/// Upright, as the camera that took it says it should be seen.
fn decode(file: &[u8]) -> Result<RgbaImage, Error> {
    let failed = |e: image::ImageError| Error::new(format!("cannot read the picture: {e}"));
    let reader = ImageReader::new(Cursor::new(file))
        .with_guessed_format()
        .map_err(|e| Error::new(format!("cannot read the picture: {e}")))?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(Error::new("a picture has to be a PNG or JPEG file"));
    }
    let mut decoder = reader.into_decoder().map_err(failed)?;
    let orientation = decoder.orientation().map_err(failed)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(failed)?;
    image.apply_orientation(orientation);
    Ok(image.into_rgba8())
}

fn premultiply(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let cover = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = ((u16::from(*channel) * cover + 127) / 255) as u8;
        }
    }
}

fn unpremultiply(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let cover = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            let whole = (u16::from(*channel) * 255 + cover / 2).checked_div(cover);
            *channel = whole.map_or(*channel, |c| c.min(255) as u8);
        }
    }
}

fn half(image: &RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    RgbaImage::from_fn((width / 2).max(1), (height / 2).max(1), |x, y| {
        let mut sum = [0u32; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let pixel = image.get_pixel((2 * x + dx).min(width - 1), (2 * y + dy).min(height - 1));
            let cover = u32::from(pixel[3]);
            for a in 0..3 {
                sum[a] += u32::from(pixel[a]) * cover;
            }
            sum[3] += cover;
        }
        let colour = |a: usize| ((sum[a] + sum[3] / 2) / sum[3].max(1)) as u8;
        image::Rgba([colour(0), colour(1), colour(2), ((sum[3] + 2) / 4) as u8])
    })
}
