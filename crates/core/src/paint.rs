//! Paint: strokes kept in part space, and the texture they are baked into.

use std::collections::{HashMap, HashSet};

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::eval::place;
use crate::mesh_ops::{add, cross, dot, sub, unit};
use crate::{Error, Face, Part, Picture, Project, Surface};

/// One act of painting. Strokes lie over each other in the order they were made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Stroke {
    /// Covers whole faces, or the whole part if `faces` is absent. Without a colour it
    /// uncovers the material again.
    Fill {
        faces: Option<Vec<u32>>,
        color: Option<[f32; 3]>,
    },
    /// A round brush dabbed at one point, or drawn through several, in part space.
    Brush {
        points: Vec<[f32; 3]>,
        radius: f32,
        /// The part of the radius, from 0 to 1, over which the colour fades out.
        softness: f32,
        /// Without a colour the brush uncovers the material again.
        color: Option<[f32; 3]>,
    },
    /// A picture laid once onto the surface around a point of it, in part space.
    Sticker {
        /// Tells the stickers of a part apart, so that one can be changed.
        name: String,
        picture: String,
        centre: [f32; 3],
        /// Of length 1, out of the surface the sticker lies on.
        normal: [f32; 3],
        /// Degrees counter-clockwise seen from outside, from upright.
        rotation: f32,
        /// The height follows from the shape of the picture.
        width: f32,
        /// Shown mirrored, as on a mirrored part.
        #[serde(default)]
        flipped: bool,
    },
    /// A picture repeated over whole faces, or the whole part if `faces` is absent.
    Tiles {
        faces: Option<Vec<u32>>,
        picture: String,
        /// The width of one repeat.
        width: f32,
        #[serde(default)]
        flipped: bool,
    },
}

/// The directions to the right and up of a picture lying flat on a surface that faces
/// `normal`, upright unless it is turned by `rotation` degrees.
pub(crate) fn frame(normal: [f32; 3], rotation: f32, flipped: bool) -> [[f32; 3]; 2] {
    // Upright is towards +Y, and towards -Z where the surface itself faces up or down.
    let aim = if normal[1].abs() < 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, -1.0]
    };
    let up = unit(sub(aim, normal.map(|c| c * dot(aim, normal))));
    let (sin, cos) = rotation.to_radians().sin_cos();
    let turned = cross(normal, up);
    let up: [f32; 3] = std::array::from_fn(|a| up[a] * cos + turned[a] * sin);
    let right = cross(up, normal);
    [if flipped { right.map(|c| -c) } else { right }, up]
}

/// The paint of one part as an image, with where each face lies on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    /// Width and height in pixels.
    pub size: u32,
    /// sRGB, rows from the top.
    pub pixels: Vec<[u8; 3]>,
    uvs: HashMap<u32, Vec<[f32; 2]>>,
}

impl Texture {
    /// Bakes the paint of one part, given the surfaces of its faces. Each face gets a
    /// piece of the image of its own, flat as the face is seen head on.
    pub fn bake(part: &Part, faces: &[&Surface], pictures: &[Picture]) -> Self {
        let charts: Vec<Vec<[f32; 2]>> = faces.iter().map(|s| flatten(s)).collect();
        let extents: Vec<[f32; 2]> = charts
            .iter()
            .map(|chart| {
                chart
                    .iter()
                    .fold([0.0, 0.0], |[w, h]: [f32; 2], p| [w.max(p[0]), h.max(p[1])])
            })
            .collect();
        // Paint is in part space and the image is measured in model space.
        let stretch = part
            .transform
            .scale
            .iter()
            .product::<f32>()
            .abs()
            .cbrt()
            .max(1e-6);
        let wanted = part
            .paint
            .iter()
            .filter_map(|stroke| match stroke {
                Stroke::Sticker { picture, width, .. } | Stroke::Tiles { picture, width, .. } => {
                    let pixels = named(pictures, picture).image.width();
                    Some(pixels as f32 / (width * stretch))
                }
                _ => None,
            })
            .fold(0.0, f32::max);
        let (size, scale, cells) = pack(&extents, wanted);
        // The width of one pixel of the image in part space.
        let step = 1.0 / (scale * stretch);
        let normals: HashMap<u32, [f32; 3]> = part
            .faces
            .iter()
            .map(|face| (face.id, part.face_geometry(face).0))
            .collect();

        let base = faces.first().map_or([0.0; 3], |s| s.color);
        let mut pixels = vec![bytes(base); (size * size) as usize];
        let mut uvs = HashMap::new();
        for ((surface, chart), cell) in faces.iter().zip(&charts).zip(cells) {
            let corners: Vec<[f32; 2]> = chart
                .iter()
                .map(|p| p.map(|c| c * scale + GUTTER as f32 + 0.5))
                .collect();
            uvs.insert(
                surface.face,
                corners
                    .iter()
                    .map(|p| std::array::from_fn(|a| (cell.at[a] as f32 + p[a]) / size as f32))
                    .collect(),
            );

            // Where in part space each pixel of the piece is.
            let places: Vec<[f32; 3]> = (0..cell.size[1])
                .flat_map(|y| (0..cell.size[0]).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
                .map(|pixel| {
                    let (triangle, weights) = nearest(&surface.triangles, &corners, pixel);
                    triangle
                        .iter()
                        .zip(weights)
                        .fold([0.0; 3], |sum, (&corner, weight)| {
                            let vertex = part.vertices[surface.vertices[corner]];
                            add(sum, vertex.map(|c| c * weight))
                        })
                })
                .collect();
            // A tile at a time, so that each pixel is measured against nearby lines only.
            let [width, height] = cell.size.map(|side| side as usize);
            for top in (0..height).step_by(TILE) {
                for left in (0..width).step_by(TILE) {
                    let tile = (top..height.min(top + TILE))
                        .flat_map(|y| (left..width.min(left + TILE)).map(move |x| (x, y)));
                    let marks = reaching(
                        &part.paint,
                        pictures,
                        step,
                        (surface.face, normals[&surface.face]),
                        tile.clone().map(|(x, y)| places[y * width + x]),
                    );
                    if marks.is_empty() {
                        continue;
                    }
                    for (x, y) in tile {
                        let at =
                            (cell.at[1] as usize + y) * size as usize + cell.at[0] as usize + x;
                        pixels[at] = bytes(colour(&marks, base, places[y * width + x]));
                    }
                }
            }
        }
        Self { size, pixels, uvs }
    }

    /// Where the corners of a face are on the image, from (0, 0) at the top left to
    /// (1, 1), in the order of the points of its `Surface`.
    pub fn uvs(&self, face: u32) -> &[[f32; 2]] {
        &self.uvs[&face]
    }

    /// The sRGB colour at a place, blended from the nearest pixels.
    pub fn sample(&self, uv: [f32; 2]) -> [f32; 3] {
        let last = self.size - 1;
        let [x, y] = uv.map(|c| (c * self.size as f32 - 0.5).clamp(0.0, last as f32));
        let (left, top) = (x as u32, y as u32);
        let (right, bottom) = ((left + 1).min(last), (top + 1).min(last));
        let (across, down) = (x - left as f32, y - top as f32);
        let pixel = |x: u32, y: u32| self.pixels[(y * self.size + x) as usize];
        let [a, b, c, d] = [
            pixel(left, top),
            pixel(right, top),
            pixel(left, bottom),
            pixel(right, bottom),
        ];
        std::array::from_fn(|k| {
            let row = |from: u8, to: u8| f32::from(from) * (1.0 - across) + f32::from(to) * across;
            (row(a[k], b[k]) * (1.0 - down) + row(c[k], d[k]) * down) / 255.0
        })
    }
}

/// Where one sticker of a part is, for showing and dragging it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sticker {
    pub name: String,
    /// In the part's own units.
    pub width: f32,
    pub rotation: f32,
    /// In the part's own axes.
    pub centre: [f32; 3],
    /// In model space at rest: top left, top right, bottom right, bottom left.
    pub corners: [[f32; 3]; 4],
}

impl Project {
    /// The stickers of a part, the topmost last. The project must be valid.
    pub fn stickers(&self, part: &Part) -> Vec<Sticker> {
        let stickers = part.paint.iter().filter_map(|stroke| {
            let Stroke::Sticker {
                name,
                picture,
                centre,
                normal,
                rotation,
                width,
                flipped,
            } = stroke
            else {
                return None;
            };
            let image = &named(&self.pictures, picture).image;
            let height = width * image.height() as f32 / image.width() as f32;
            let [right, up] = frame(*normal, *rotation, *flipped);
            let corners = [[-1.0, 1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]].map(|[x, y]| {
                let at = std::array::from_fn(|a| {
                    centre[a] + (right[a] * x * width + up[a] * y * height) / 2.0
                });
                place(&part.transform, at)
            });
            Some(Sticker {
                name: name.clone(),
                width: *width,
                rotation: *rotation,
                centre: *centre,
                corners,
            })
        });
        stickers.collect()
    }

    /// The texture of every painted part, by name. The project must be valid.
    pub fn textures(&self) -> HashMap<&str, Texture> {
        if self.parts.iter().all(|p| p.paint.is_empty()) {
            return HashMap::new();
        }
        let surfaces = self.surfaces();
        self.parts
            .iter()
            .filter(|p| !p.paint.is_empty())
            .map(|part| {
                let faces: Vec<&Surface> =
                    surfaces.iter().filter(|s| s.part == part.name).collect();
                (
                    part.name.as_str(),
                    Texture::bake(part, &faces, &self.pictures),
                )
            })
            .collect()
    }
}

/// The smallest and, short of faces not fitting at all, the largest side of a texture.
const SIZES: (u32, u32) = (512, 2048);

/// How squarely a face has to look the way a sticker does to take it: less than about
/// 80 degrees off.
const FACING: f32 = 0.2;

/// The pixels each face should get, or one cut into many would be left with little but gutter.
const PER_FACE: usize = 144;

/// Pixels around each face that carry its paint on, so that blending never picks up
/// a neighbour on the image.
const GUTTER: u32 = 2;

/// The side of the squares of pixels that are painted together.
const TILE: usize = 16;

/// The corners of a face in its own plane, the smallest at (0, 0).
fn flatten(surface: &Surface) -> Vec<[f32; 2]> {
    let n = surface.normal;
    let aside = if n[0].abs() < 0.9 {
        [0.0, n[2], -n[1]]
    } else {
        [-n[2], 0.0, n[0]]
    };
    let u = unit(aside);
    let v = cross(n, u);
    let flat: Vec<[f32; 2]> = surface
        .points
        .iter()
        .map(|&p| [dot(p, u), dot(p, v)])
        .collect();
    let low = flat.iter().fold([f32::INFINITY; 2], |low, p| {
        [low[0].min(p[0]), low[1].min(p[1])]
    });
    flat.iter()
        .map(|p| [p[0] - low[0], p[1] - low[1]])
        .collect()
}

#[derive(Clone, Copy, Default)]
struct Cell {
    at: [u32; 2],
    size: [u32; 2],
}

fn named<'a>(pictures: &'a [Picture], name: &str) -> &'a Picture {
    let found = pictures.iter().find(|p| p.name == name);
    found.expect("a valid project has every picture it names")
}

/// The size of the image, the pixels per metre and a cell for each extent. The image
/// grows as far as it may to give `wanted` pixels per metre.
fn pack(extents: &[[f32; 2]], wanted: f32) -> (u32, f32, Vec<Cell>) {
    let (mut size, largest) = SIZES;
    while size < largest && ((size * size) as usize) < extents.len() * PER_FACE {
        size *= 2;
    }
    while size < largest && shelves(extents, wanted, size).is_none() {
        size *= 2;
    }
    while shelves(extents, 0.0, size).is_none() {
        size *= 2;
    }
    let area: f32 = extents.iter().map(|e| e[0] * e[1]).sum();
    let mut scale = size as f32 / area.sqrt().max(1e-3);
    loop {
        if let Some(cells) = shelves(extents, scale, size) {
            return (size, scale, cells);
        }
        scale *= 0.95;
    }
}

/// Rows of cells, the tallest first; nothing if they do not fit.
fn shelves(extents: &[[f32; 2]], scale: f32, size: u32) -> Option<Vec<Cell>> {
    let mut cells: Vec<Cell> = extents
        .iter()
        .map(|extent| Cell {
            at: [0, 0],
            size: extent.map(|e| {
                let pixels = (e * scale - 1e-3).ceil().clamp(0.0, size as f32);
                pixels as u32 + 1 + 2 * GUTTER
            }),
        })
        .collect();
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(cells[i].size[1]));
    let (mut x, mut y, mut row) = (0, 0, 0);
    for i in order {
        let [width, height] = cells[i].size;
        if x + width > size {
            (x, y, row) = (0, y + row, 0);
        }
        if width > size || y + height > size {
            return None;
        }
        cells[i].at = [x, y];
        x += width;
        row = row.max(height);
    }
    Some(cells)
}

/// The triangle a pixel is in, or else nearest to being in, with the weights of its
/// corners there; outside it they carry on beyond the edge.
fn nearest(
    triangles: &[[usize; 3]],
    corners: &[[f32; 2]],
    [x, y]: [f32; 2],
) -> ([usize; 3], [f32; 3]) {
    let side = |from: [f32; 2], to: [f32; 2], p: [f32; 2]| {
        (to[0] - from[0]) * (p[1] - from[1]) - (to[1] - from[1]) * (p[0] - from[0])
    };
    let weighed = triangles.iter().filter_map(|&triangle| {
        let [a, b, c] = triangle.map(|i| corners[i]);
        let area = side(a, b, c);
        let weights = [(b, c), (c, a), (a, b)].map(|(from, to)| side(from, to, [x, y]) / area);
        (area.abs() > 1e-3).then_some((triangle, weights))
    });
    let least = |weights: [f32; 3]| weights.into_iter().fold(f32::INFINITY, f32::min);
    weighed
        .max_by(|a, b| least(a.1).total_cmp(&least(b.1)))
        // A face too thin to have an inside on the image.
        .unwrap_or((triangles[0], [1.0 / 3.0; 3]))
}

/// A stroke as far as it can show somewhere.
enum Mark<'a> {
    Fill(Option<[f32; 3]>),
    Brush {
        /// Only the pieces of the line that come near enough.
        segments: Vec<[&'a [f32; 3]; 2]>,
        radius: f32,
        softness: f32,
        color: Option<[f32; 3]>,
    },
    Picture {
        /// The picture at the size that suits the pixels it goes onto.
        image: &'a RgbaImage,
        centre: [f32; 3],
        /// Each scaled so that its dot product with a place counts whole pictures.
        right: [f32; 3],
        up: [f32; 3],
        /// The way a sticker faces and how far from its plane it reaches; none for tiles,
        /// which are everywhere.
        sticker: Option<([f32; 3], f32)>,
    },
}

/// What can show on the pixels of a face that are at `places`.
fn reaching<'a>(
    strokes: &'a [Stroke],
    pictures: &'a [Picture],
    step: f32,
    (face, facing): (u32, [f32; 3]),
    places: impl Iterator<Item = [f32; 3]>,
) -> Vec<Mark<'a>> {
    let start = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let (low, high) = places.fold(start, |(low, high), p| {
        (
            std::array::from_fn(|a| low[a].min(p[a])),
            std::array::from_fn(|a: usize| high[a].max(p[a])),
        )
    });
    let lay = |picture: &str, width: f32, [right, up]: [[f32; 3]; 2]| {
        let image = &named(pictures, picture).image;
        let height = width * image.height() as f32 / image.width() as f32;
        let level = image.level(step * image.width() as f32 / width);
        let right = right.map(|c| c / width);
        (level, right, up.map(|c| c / height), height)
    };
    let marks = strokes.iter().filter_map(|stroke| match stroke {
        Stroke::Fill { faces, color } => faces
            .as_ref()
            .is_none_or(|f| f.contains(&face))
            .then_some(Mark::Fill(*color)),
        Stroke::Brush {
            points,
            radius,
            softness,
            color,
        } => {
            let last = points.len() - 1;
            let segments: Vec<_> = (0..last.max(1))
                .map(|i| [&points[i], &points[(i + 1).min(last)]])
                .filter(|[from, to]| {
                    (0..3).all(|a| {
                        from[a].max(to[a]) >= low[a] - radius
                            && from[a].min(to[a]) <= high[a] + radius
                    })
                })
                .collect();
            (!segments.is_empty()).then_some(Mark::Brush {
                segments,
                radius: *radius,
                softness: *softness,
                color: *color,
            })
        }
        Stroke::Sticker {
            picture,
            centre,
            normal,
            rotation,
            width,
            flipped,
            ..
        } => {
            // A face turned away, as the back of a thin part, is left alone.
            if dot(facing, *normal) < FACING {
                return None;
            }
            let axes = frame(*normal, *rotation, *flipped);
            let (image, right, up, height) = lay(picture, *width, axes);
            let depth = width.max(height) / 2.0;
            let far =
                dot([*width, height, 2.0 * depth], [*width, height, 2.0 * depth]).sqrt() / 2.0;
            (0..3)
                .all(|a| centre[a] >= low[a] - far && centre[a] <= high[a] + far)
                .then_some(Mark::Picture {
                    image,
                    centre: *centre,
                    right,
                    up,
                    sticker: Some((*normal, depth)),
                })
        }
        Stroke::Tiles {
            faces,
            picture,
            width,
            flipped,
        } => faces.as_ref().is_none_or(|f| f.contains(&face)).then(|| {
            // Laid along the axis the face is most square to, from the part's origin,
            // so that the pattern runs on across faces that are cut apart.
            let axis = (0..3)
                .max_by(|&a, &b| facing[a].abs().total_cmp(&facing[b].abs()))
                .expect("three axes");
            let mut along = [0.0; 3];
            along[axis] = facing[axis].signum();
            let (image, right, up, _) = lay(picture, *width, frame(along, 0.0, *flipped));
            Mark::Picture {
                image,
                centre: [0.0; 3],
                right,
                up,
                sticker: None,
            }
        }),
    });
    marks.collect()
}

fn colour(marks: &[Mark], base: [f32; 3], place: [f32; 3]) -> [f32; 3] {
    marks.iter().fold(base, |under, mark| match mark {
        Mark::Fill(color) => color.unwrap_or(base),
        Mark::Brush {
            segments,
            radius,
            softness,
            color,
        } => {
            let cover = coverage(distance(segments, place), *radius, *softness);
            let over = color.unwrap_or(base);
            std::array::from_fn(|a| under[a] + (over[a] - under[a]) * cover)
        }
        Mark::Picture {
            image,
            centre,
            right,
            up,
            sticker,
        } => {
            let from = sub(place, *centre);
            let [across, down] = [0.5 + dot(from, *right), 0.5 - dot(from, *up)];
            let [over, cover] = match sticker {
                None => [true, true],
                Some((normal, depth)) => [
                    [across, down].iter().all(|c| (0.0..=1.0).contains(c)),
                    dot(from, *normal).abs() <= *depth,
                ],
            };
            if !(over && cover) {
                return under;
            }
            let [r, g, b, a] = read(image, [across, down], sticker.is_none());
            std::array::from_fn(|k| under[k] + ([r, g, b][k] - under[k]) * a)
        }
    })
}

/// The colour and cover at a place of a picture, from (0, 0) at its top left to (1, 1),
/// blended from the nearest pixels. With `repeat` the picture goes on past its edges.
fn read(image: &RgbaImage, place: [f32; 2], repeat: bool) -> [f32; 4] {
    let sides = [image.width(), image.height()];
    let [x, y]: [f32; 2] = std::array::from_fn(|a| place[a] * sides[a] as f32 - 0.5);
    let index = |at: f32, side: u32| {
        let at = at as i64;
        let side = i64::from(side);
        let at = if repeat {
            at.rem_euclid(side)
        } else {
            at.clamp(0, side - 1)
        };
        at as u32
    };
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (x - left, y - top);
    let mut sum = [0.0; 4];
    for (dx, wx) in [(0.0, 1.0 - across), (1.0, across)] {
        for (dy, wy) in [(0.0, 1.0 - down), (1.0, down)] {
            let pixel = image.get_pixel(index(left + dx, sides[0]), index(top + dy, sides[1]));
            let cover = f32::from(pixel[3]) / 255.0 * wx * wy;
            for k in 0..3 {
                sum[k] += f32::from(pixel[k]) / 255.0 * cover;
            }
            sum[3] += cover;
        }
    }
    let [r, g, b, a] = sum;
    let part = a.max(1e-6);
    [r / part, g / part, b / part, a]
}

/// How far a point is from the nearest of the segments.
fn distance(segments: &[[&[f32; 3]; 2]], p: [f32; 3]) -> f32 {
    let squared = segments
        .iter()
        .map(|&[&from, &to]| {
            let along = sub(to, from);
            let length = dot(along, along);
            let t = if length > 0.0 {
                (dot(sub(p, from), along) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = sub(p, add(from, along.map(|c| c * t)));
            dot(off, off)
        })
        .fold(f32::INFINITY, f32::min);
    squared.sqrt()
}

fn coverage(distance: f32, radius: f32, softness: f32) -> f32 {
    if distance >= radius {
        return 0.0;
    }
    let t = ((radius - distance) / (radius * softness).max(1e-6)).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bytes(color: [f32; 3]) -> [u8; 3] {
    color.map(|c| (c * 255.0).round() as u8)
}

/// A face split off another is covered by every fill that covered that one.
pub(crate) fn inherit(part: &mut Part, from: u32, to: u32) {
    for stroke in &mut part.paint {
        if let Stroke::Fill {
            faces: Some(faces), ..
        }
        | Stroke::Tiles {
            faces: Some(faces), ..
        } = stroke
            && faces.contains(&from)
        {
            faces.push(to);
        }
    }
}

/// Where a sticker asked for at `position` lies: that point moved flat onto the plane
/// of the face, the nearest one if none is named, and the face's normal.
pub(crate) fn lay(
    part: &Part,
    position: [f32; 3],
    face: Option<u32>,
) -> Result<([f32; 3], [f32; 3]), Error> {
    if !position.iter().all(|c| c.is_finite()) {
        return Err(Error::new("a position needs finite numbers"));
    }
    let face = match face {
        Some(id) => part
            .faces
            .iter()
            .find(|f| f.id == id)
            .ok_or_else(|| Error::new(format!("part '{}' has no face {id}", part.name)))?,
        None => part
            .faces
            .iter()
            .min_by(|a, b| away(part, a, position).total_cmp(&away(part, b, position)))
            .ok_or_else(|| Error::new(format!("part '{}' has no faces", part.name)))?,
    };
    let (normal, middle) = part.face_geometry(face);
    let height = dot(sub(position, middle), normal);
    Ok((sub(position, normal.map(|c| c * height)), normal))
}

/// How far a point is from a face, taken as a fan of triangles around its middle.
fn away(part: &Part, face: &Face, p: [f32; 3]) -> f32 {
    let middle = part.face_geometry(face).1;
    let corners = face.vertices.len();
    (0..corners)
        .map(|i| {
            let [a, b] = [i, (i + 1) % corners].map(|i| part.vertices[face.vertices[i]]);
            from_triangle(p, [middle, a, b])
        })
        .fold(f32::INFINITY, f32::min)
}

fn from_triangle(p: [f32; 3], [a, b, c]: [[f32; 3]; 3]) -> f32 {
    let normal = unit(cross(sub(b, a), sub(c, a)));
    let height = dot(sub(p, a), normal);
    let foot = sub(p, normal.map(|c| c * height));
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(from, to)| dot(cross(sub(to, from), sub(foot, from)), normal) >= 0.0);
    if inside {
        height.abs()
    } else {
        distance(&[[&a, &b], [&b, &c], [&c, &a]], p)
    }
}

/// Where among the strokes of a part its sticker of this name is.
pub(crate) fn sticker(part: &Part, wanted: &str) -> Result<usize, Error> {
    let names = || {
        part.paint.iter().filter_map(|stroke| match stroke {
            Stroke::Sticker { name, .. } => Some(name),
            _ => None,
        })
    };
    part.paint
        .iter()
        .position(|stroke| matches!(stroke, Stroke::Sticker { name, .. } if name == wanted))
        .ok_or_else(|| {
            let found: Vec<&str> = names().map(String::as_str).collect();
            Error::new(if found.is_empty() {
                format!(
                    "part '{}' has no stickers, add one with add_sticker",
                    part.name
                )
            } else {
                format!(
                    "part '{}' has no sticker '{wanted}'; use one of: {}",
                    part.name,
                    found.join(", ")
                )
            })
        })
}

pub(crate) fn mirror(strokes: &mut [Stroke]) {
    for stroke in strokes {
        match stroke {
            Stroke::Brush { points, .. } => {
                for point in points {
                    point[0] = -point[0];
                }
            }
            Stroke::Sticker {
                centre,
                normal,
                rotation,
                flipped,
                ..
            } => {
                centre[0] = -centre[0];
                normal[0] = -normal[0];
                *rotation = -*rotation;
                *flipped = !*flipped;
            }
            Stroke::Tiles { flipped, .. } => *flipped = !*flipped,
            Stroke::Fill { .. } => {}
        }
    }
}

pub(crate) fn validate(part: &Part, pictures: &HashSet<&str>) -> Result<(), Error> {
    let fail = |problem: &str| {
        Err(Error::new(format!(
            "part '{}', paint: {problem}",
            part.name
        )))
    };
    let odd_faces = |faces: &Option<Vec<u32>>| {
        faces
            .as_ref()
            .is_some_and(|f| f.is_empty() || f.iter().collect::<HashSet<_>>().len() != f.len())
    };
    let mut stickers = HashSet::new();
    for stroke in &part.paint {
        if let Stroke::Sticker { picture, width, .. } | Stroke::Tiles { picture, width, .. } =
            stroke
        {
            if !pictures.contains(picture.as_str()) {
                return fail(&format!(
                    "there is no picture named '{picture}'; import it with add_picture"
                ));
            }
            if !(*width > 0.0 && width.is_finite()) {
                return fail("the width of a picture must be more than 0");
            }
        }
        let color = match stroke {
            Stroke::Fill { faces, color } => {
                if odd_faces(faces) {
                    return fail("a fill needs at least one face, each named once");
                }
                *color
            }
            Stroke::Tiles { faces, .. } => {
                if odd_faces(faces) {
                    return fail("a fill needs at least one face, each named once");
                }
                None
            }
            Stroke::Sticker {
                name,
                centre,
                normal,
                rotation,
                ..
            } => {
                if name.trim().is_empty() || !stickers.insert(name) {
                    return fail("each sticker of a part needs a name of its own");
                }
                let mut numbers = centre.iter().chain(normal).chain([rotation]);
                if !numbers.all(|c| c.is_finite()) || (dot(*normal, *normal) - 1.0).abs() > 1e-3 {
                    return fail("a sticker needs finite numbers and a normal of length 1");
                }
                None
            }
            Stroke::Brush {
                points,
                radius,
                softness,
                color,
            } => {
                if points.is_empty() || !points.iter().flatten().all(|c| c.is_finite()) {
                    return fail("a brush needs at least one point of finite numbers");
                }
                if !(*radius > 0.0 && radius.is_finite()) {
                    return fail("the radius must be more than 0");
                }
                if !(0.0..=1.0).contains(softness) {
                    return fail("the softness must be from 0 to 1");
                }
                *color
            }
        };
        if color.is_some_and(|c| !c.iter().all(|c| (0.0..=1.0).contains(c))) {
            return fail("each channel of a colour must be from 0 to 1");
        }
    }
    Ok(())
}
