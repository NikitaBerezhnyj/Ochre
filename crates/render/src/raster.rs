//! One view: an orthographic camera, a depth buffer and lit triangles.

use ochre_core::{Surface, Texture};

use crate::Image;

/// Where the light comes from, as seen by the camera: left, up and behind it.
const LIGHT: [f32; 3] = [-0.398, 0.597, 0.697];

/// Unit axes of the picture in model space.
#[derive(Clone, Copy)]
pub(crate) struct Camera {
    pub right: [f32; 3],
    pub up: [f32; 3],
    /// From the model to the viewer.
    pub toward: [f32; 3],
}

impl Camera {
    /// Right, up and nearness.
    fn view(&self, p: [f32; 3]) -> [f32; 3] {
        [self.right, self.up, self.toward].map(|axis| dot(axis, p))
    }
}

pub(crate) struct Tile {
    pub image: Image,
    camera: Camera,
    /// The view-space point in the middle of the picture, and pixels per metre.
    middle: [f32; 2],
    scale: f32,
    /// Nearness of what each pixel shows.
    depth: Vec<f32>,
    /// Index of the surface each pixel shows.
    pub faces: Vec<Option<usize>>,
}

impl Tile {
    /// Frames `points` with a margin on each side, given as a part of the size.
    pub fn new(
        camera: Camera,
        points: &[[f32; 3]],
        size: u32,
        margin: f32,
        background: [u8; 3],
    ) -> Self {
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for &p in points {
            let p = camera.view(p);
            min = std::array::from_fn(|a| min[a].min(p[a]));
            max = std::array::from_fn(|a| max[a].max(p[a]));
        }
        let extent = (max[0] - min[0]).max(max[1] - min[1]).max(1e-3);
        let pixels = size as usize * size as usize;
        Self {
            image: Image::filled(size, size, background),
            camera,
            middle: std::array::from_fn(|a| (min[a] + max[a]) / 2.0),
            scale: size as f32 * (1.0 - 2.0 * margin) / extent,
            depth: vec![f32::NEG_INFINITY; pixels],
            faces: vec![None; pixels],
        }
    }

    /// Pixel position, rows from the top, and nearness.
    pub fn project(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, near] = self.camera.view(p);
        let half = self.image.width as f32 / 2.0;
        [
            half + (x - self.middle[0]) * self.scale,
            half - (y - self.middle[1]) * self.scale,
            near,
        ]
    }

    /// Both sides are drawn, so that planes and open meshes never vanish.
    pub fn face(&mut self, index: usize, surface: &Surface, texture: Option<&Texture>) {
        // Which side is seen is settled once for the face: a smooth normal may tip away
        // near the outline.
        let back = self.camera.view(surface.normal)[2] < 0.0;
        let normals: Vec<_> = surface
            .normals
            .iter()
            .map(|&n| {
                let n = self.camera.view(n);
                if back { n.map(|c| -c) } else { n }
            })
            .collect();
        let uvs = texture.map(|t| t.uvs(surface.face));
        for triangle in &surface.triangles {
            let corners = triangle.map(|i| self.project(surface.points[i]));
            let normals = triangle.map(|i| normals[i]);
            let paint = texture.zip(uvs.map(|uvs| triangle.map(|i| uvs[i])));
            self.triangle(corners, normals, surface.color, paint, index);
        }
    }

    fn triangle(
        &mut self,
        [a, b, c]: [[f32; 3]; 3],
        normals: [[f32; 3]; 3],
        color: [f32; 3],
        paint: Option<(&Texture, [[f32; 2]; 3])>,
        index: usize,
    ) {
        // Twice the area of the triangle (from, to, p), signed.
        let side = |from: [f32; 3], to: [f32; 3], x: f32, y: f32| {
            (to[0] - from[0]) * (y - from[1]) - (to[1] - from[1]) * (x - from[0])
        };
        let area = side(a, b, c[0], c[1]);
        if area.abs() < 1e-6 {
            return;
        }
        let size = self.image.width as usize;
        let range = |axis: usize| {
            let low = a[axis].min(b[axis]).min(c[axis]).floor().max(0.0);
            let high = a[axis].max(b[axis]).max(c[axis]).ceil().max(0.0);
            low as usize..(high as usize).min(size)
        };
        for y in range(1) {
            for x in range(0) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let weights =
                    [side(b, c, px, py), side(c, a, px, py), side(a, b, px, py)].map(|w| w / area);
                // A little slack leaves no gaps between neighbouring triangles.
                if weights.iter().any(|&w| w < -1e-5) {
                    continue;
                }
                let near = dot(weights, [a[2], b[2], c[2]]);
                let at = y * size + x;
                if near > self.depth[at] {
                    self.depth[at] = near;
                    self.faces[at] = Some(index);
                    let normal = std::array::from_fn(|k| dot(weights, normals.map(|n| n[k])));
                    let color = paint.map_or(color, |(texture, uvs)| {
                        texture.sample(std::array::from_fn(|k| dot(weights, uvs.map(|uv| uv[k]))))
                    });
                    self.image.pixels[at] = shaded(color, normal);
                }
            }
        }
    }

    /// A one-pixel line, hidden where something is within `bias` of it or nearer.
    pub fn line(&mut self, from: [f32; 3], to: [f32; 3], bias: f32, color: [u8; 3]) {
        let (a, b) = (self.project(from), self.project(to));
        let size = self.image.width as usize;
        // Only the stretch inside the picture is walked: a line may be far longer.
        let (mut first, mut last) = (0.0f32, 1.0f32);
        for k in [0, 1] {
            let along = b[k] - a[k];
            if along != 0.0 {
                let (t, u) = (-a[k] / along, (size as f32 - a[k]) / along);
                (first, last) = (first.max(t.min(u)), last.min(t.max(u)));
            }
        }
        if first > last {
            return;
        }
        let length = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
        let steps = (length * (last - first)).ceil().max(1.0);
        for i in 0..=steps as usize {
            let t = first + (last - first) * i as f32 / steps;
            let [x, y, near] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
            if x < 0.0 || y < 0.0 || x >= size as f32 || y >= size as f32 {
                continue;
            }
            let at = y as usize * size + x as usize;
            if near - bias > self.depth[at] {
                self.image.pixels[at] = color;
            }
        }
    }
}

fn shaded(color: [f32; 3], normal: [f32; 3]) -> [u8; 3] {
    let length = dot(normal, normal).sqrt().max(1e-6);
    let shade = 0.35 + 0.65 * (0.5 + 0.5 * dot(normal, LIGHT) / length);
    color.map(|c| (c * shade * 255.0).round() as u8)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
