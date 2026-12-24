//! Paint: strokes kept in part space, and the texture they are baked into.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::mesh_ops::{add, dot, sub, unit};
use crate::{Error, Part, Project, Surface};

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
    pub fn bake(part: &Part, faces: &[&Surface]) -> Self {
        let charts: Vec<Vec<[f32; 2]>> = faces.iter().map(|s| flatten(s)).collect();
        let extents: Vec<[f32; 2]> = charts
            .iter()
            .map(|chart| {
                chart
                    .iter()
                    .fold([0.0, 0.0], |[w, h]: [f32; 2], p| [w.max(p[0]), h.max(p[1])])
            })
            .collect();
        let (size, scale, cells) = pack(&extents);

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
                        surface.face,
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

impl Project {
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
                (part.name.as_str(), Texture::bake(part, &faces))
            })
            .collect()
    }
}

/// The smallest and, short of faces not fitting at all, the largest side of a texture.
const SIZES: (u32, u32) = (512, 2048);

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
    let v = [
        n[1] * u[2] - n[2] * u[1],
        n[2] * u[0] - n[0] * u[2],
        n[0] * u[1] - n[1] * u[0],
    ];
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

/// The size of the image, the pixels per metre and a cell for each extent.
fn pack(extents: &[[f32; 2]]) -> (u32, f32, Vec<Cell>) {
    let (mut size, largest) = SIZES;
    while size < largest && ((size * size) as usize) < extents.len() * PER_FACE {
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
}

/// What can show on the pixels of a face that are at `places`.
fn reaching(
    strokes: &[Stroke],
    face: u32,
    places: impl Iterator<Item = [f32; 3]>,
) -> Vec<Mark<'_>> {
    let start = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let (low, high) = places.fold(start, |(low, high), p| {
        (
            std::array::from_fn(|a| low[a].min(p[a])),
            std::array::from_fn(|a: usize| high[a].max(p[a])),
        )
    });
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
    })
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
        } = stroke
            && faces.contains(&from)
        {
            faces.push(to);
        }
    }
}

pub(crate) fn mirror(strokes: &mut [Stroke]) {
    for stroke in strokes {
        if let Stroke::Brush { points, .. } = stroke {
            for point in points {
                point[0] = -point[0];
            }
        }
    }
}

pub(crate) fn validate(part: &Part) -> Result<(), Error> {
    let fail = |problem: &str| {
        Err(Error::new(format!(
            "part '{}', paint: {problem}",
            part.name
        )))
    };
    for stroke in &part.paint {
        let color = match stroke {
            Stroke::Fill { faces, color } => {
                if faces.as_ref().is_some_and(|f| {
                    f.is_empty() || f.iter().collect::<HashSet<_>>().len() != f.len()
                }) {
                    return fail("a fill needs at least one face, each named once");
                }
                *color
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
