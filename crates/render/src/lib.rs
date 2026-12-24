//! Draws a project into images on the CPU, so that no window or GPU is needed.

mod labels;
mod overlay;
mod raster;

use std::collections::HashMap;

use ochre_core::{Error, Project, Surface, Texture};
use raster::{Camera, Tile};

const MARGIN: f32 = 0.08;
const BACKGROUND: [u8; 3] = [112, 116, 124];
const GRID: [u8; 3] = [152, 156, 164];
const SEPARATOR: [u8; 3] = [40, 42, 46];

/// Side of one view in pixels.
pub const SIZES: std::ops::RangeInclusive<u32> = 64..=2048;

/// Frames in one contact sheet.
pub const FRAMES: std::ops::RangeInclusive<u32> = 1..=32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Front,
    Back,
    /// From the model's own left, which is +X.
    Left,
    Right,
    /// Seen from above, the model's front at the bottom.
    Top,
    /// From the front, the model's left and above.
    ThreeQuarter,
}

impl View {
    pub const ALL: [Self; 6] = [
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::ThreeQuarter,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::ThreeQuarter => "three-quarter",
        }
    }

    fn camera(self) -> Camera {
        let (right, up, toward) = match self {
            Self::Front => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            Self::Back => ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
            Self::Left => ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            Self::Right => ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
            Self::Top => ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
            // 45 degrees round from the front, 30 degrees up.
            Self::ThreeQuarter => {
                let (h, s, c) = (std::f32::consts::FRAC_1_SQRT_2, 0.5, 0.866_025_4);
                ([h, 0.0, -h], [-s * h, c, -s * h], [c * h, s, c * h])
            }
        };
        Camera { right, up, toward }
    }
}

impl std::str::FromStr for View {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        let found = Self::ALL.into_iter().find(|v| v.name() == name);
        found.ok_or_else(|| {
            let names = Self::ALL.map(Self::name).join(", ");
            Error::new(format!("there is no view '{name}'; use one of: {names}"))
        })
    }
}

/// An RGB picture, rows from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 3]>,
}

impl Image {
    fn filled(width: u32, height: u32, color: [u8; 3]) -> Self {
        let pixels = vec![color; width as usize * height as usize];
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        self.pixels[(y * self.width + x) as usize]
    }

    /// Pixels outside the picture are dropped.
    fn set(&mut self, x: u32, y: u32, color: [u8; 3]) {
        if x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize] = color;
        }
    }

    pub fn to_png(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(self.pixels.as_flattened()))
            .expect("the pixels match the size and memory can be written");
        bytes
    }
}

/// Draws the views as square tiles of `size` pixels, in the given order, row by
/// row in a nearly square sheet separated by one-pixel lines. Each view is
/// framed to fit the model. With `labels`, the visible faces of that part are
/// outlined and marked with their ids. With `bones`, the skeleton at rest is drawn
/// over everything: a mark on each joint and a line to it from its parent's.
pub fn render(
    project: &Project,
    views: &[View],
    size: u32,
    labels: Option<&str>,
    bones: bool,
) -> Result<Image, Error> {
    if views.is_empty() {
        return Err(Error::new("choose at least one view to render"));
    }
    check_size(size)?;
    if let Some(name) = labels {
        project.part(name)?;
    }

    let surfaces = project.surfaces();
    let skeleton = if bones { &project.skeleton[..] } else { &[] };
    let points: Vec<_> = surfaces
        .iter()
        .flat_map(|s| s.points.iter().copied())
        .chain(skeleton.iter().map(|b| b.head))
        .collect();
    let bounds = Bounds::of(&points);
    let textures = project.textures();
    let tiles = views.iter().map(|view| {
        let camera = view.camera();
        let mut tile = draw(&surfaces, &textures, &points, &bounds, camera, size, labels);
        overlay::draw(&mut tile, skeleton);
        tile.image
    });
    Ok(tiled(tiles.collect(), size))
}

/// Draws `frames` evenly spaced moments of a clip as square tiles of `size` pixels, row by
/// row, and returns their times in seconds. All frames share one framing, so that what moves
/// is seen to move. A looping clip's end is left out, being its start again.
pub fn sheet(
    project: &Project,
    clip: &str,
    view: View,
    frames: u32,
    size: u32,
) -> Result<(Image, Vec<f32>), Error> {
    let clip = project.clip(clip)?;
    check_size(size)?;
    if !FRAMES.contains(&frames) {
        return Err(Error::new(format!(
            "the number of frames must be from {} to {}",
            FRAMES.start(),
            FRAMES.end()
        )));
    }

    let gaps = if clip.looping { frames } else { frames - 1 };
    let times: Vec<f32> = (0..frames)
        .map(|i| clip.length * i as f32 / gaps.max(1) as f32)
        .collect();
    let posed: Vec<_> = times
        .iter()
        .map(|&time| project.posed_surfaces(&clip.pose_at(time)))
        .collect();
    let points: Vec<_> = posed
        .iter()
        .flatten()
        .flat_map(|s| s.points.iter().copied())
        .collect();
    let bounds = Bounds::of(&points);
    let textures = project.textures();
    let tiles = posed.iter().map(|surfaces| {
        let camera = view.camera();
        draw(surfaces, &textures, &points, &bounds, camera, size, None).image
    });
    Ok((tiled(tiles.collect(), size), times))
}

fn check_size(size: u32) -> Result<(), Error> {
    if SIZES.contains(&size) {
        return Ok(());
    }
    Err(Error::new(format!(
        "the size of a view must be from {} to {} pixels",
        SIZES.start(),
        SIZES.end()
    )))
}

/// Square pictures of `size` pixels, row by row in a nearly square sheet.
fn tiled(tiles: Vec<Image>, size: u32) -> Image {
    let count = tiles.len() as u32;
    let columns = (count as f32).sqrt().ceil() as u32;
    let rows = count.div_ceil(columns);
    let step = size + 1;
    let mut sheet = Image::filled(columns * step - 1, rows * step - 1, SEPARATOR);
    // Places left over look like empty views, not like thick separators.
    for i in 0..columns * rows {
        let tile = tiles.get(i as usize);
        let (left, top) = (i % columns * step, i / columns * step);
        for y in 0..size {
            for x in 0..size {
                let color = tile.map_or(BACKGROUND, |tile| tile.pixel(x, y));
                sheet.set(left + x, top + y, color);
            }
        }
    }
    sheet
}

fn draw(
    surfaces: &[Surface],
    textures: &HashMap<&str, Texture>,
    points: &[[f32; 3]],
    bounds: &Bounds,
    camera: Camera,
    size: u32,
    labels: Option<&str>,
) -> Tile {
    let corners = bounds.corners();
    let framed = if points.is_empty() {
        &corners[..]
    } else {
        points
    };
    let mut tile = Tile::new(camera, framed, size, MARGIN, BACKGROUND);
    for (index, surface) in surfaces.iter().enumerate() {
        tile.face(index, surface, textures.get(surface.part));
    }
    floor(&mut tile, bounds);
    if let Some(part) = labels {
        labels::draw(&mut tile, surfaces, part);
    }
    tile
}

/// A square of grid lines on Y = 0, under and around the model.
fn floor(tile: &mut Tile, bounds: &Bounds) {
    let extent = bounds.extent();
    // A power of ten that puts from 2 to 20 cells along the model.
    let step = 10f32.powf((extent / 2.0).log10().floor());
    let [x, z] = [0, 2].map(|a| {
        let middle = (bounds.min[a] + bounds.max[a]) / 2.0;
        let first = ((middle - extent) / step).floor() as i32;
        let last = ((middle + extent) / step).ceil() as i32;
        (first..=last)
            .map(|i| i as f32 * step)
            .collect::<Vec<f32>>()
    });
    // Behind a face lying on the floor, not through it.
    let bias = extent * 1e-3;
    for &at in &x {
        tile.line([at, 0.0, z[0]], [at, 0.0, z[z.len() - 1]], bias, GRID);
    }
    for &at in &z {
        tile.line([x[0], 0.0, at], [x[x.len() - 1], 0.0, at], bias, GRID);
    }
}

struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds {
    /// An empty project gets a metre of room standing on the floor.
    fn of(points: &[[f32; 3]]) -> Self {
        let mut points = points.iter();
        let Some(&first) = points.next() else {
            return Self {
                min: [-0.5, 0.0, -0.5],
                max: [0.5, 1.0, 0.5],
            };
        };
        let (mut min, mut max) = (first, first);
        for p in points {
            min = std::array::from_fn(|a| min[a].min(p[a]));
            max = std::array::from_fn(|a| max[a].max(p[a]));
        }
        Self { min, max }
    }

    /// The longest side, never zero.
    fn extent(&self) -> f32 {
        (0..3)
            .map(|a| self.max[a] - self.min[a])
            .fold(1e-3, f32::max)
    }

    fn corners(&self) -> [[f32; 3]; 8] {
        std::array::from_fn(|i| {
            std::array::from_fn(|a| {
                if i & (1 << a) == 0 {
                    self.min[a]
                } else {
                    self.max[a]
                }
            })
        })
    }
}
