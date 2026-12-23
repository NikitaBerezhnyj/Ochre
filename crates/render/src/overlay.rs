//! The skeleton, drawn over a finished view so that no part hides it.

use ochre_core::Bone;

use crate::raster::Tile;

const BONE: [u8; 3] = [255, 214, 0];
const RIM: [u8; 3] = [0, 0, 0];

/// Pixels from the middle of a joint mark to the edge of its rim.
const MARK: i32 = 3;

pub(crate) fn draw(tile: &mut Tile, skeleton: &[Bone]) {
    for bone in skeleton {
        if let Some(parent) = skeleton
            .iter()
            .find(|b| Some(&b.name) == bone.parent.as_ref())
        {
            line(tile, parent.head, bone.head);
        }
    }
    for bone in skeleton {
        let [x, y, _] = tile.project(bone.head);
        for dy in -MARK..=MARK {
            for dx in -MARK..=MARK {
                let color = if dx.abs().max(dy.abs()) == MARK {
                    RIM
                } else {
                    BONE
                };
                set(tile, x as i32 + dx, y as i32 + dy, color);
            }
        }
    }
}

/// Two pixels wide, as a single coloured one fades to grey when a picture is compressed.
fn line(tile: &mut Tile, from: [f32; 3], to: [f32; 3]) {
    let (a, b) = (tile.project(from), tile.project(to));
    let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0);
    for i in 0..=steps as usize {
        let [x, y] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * i as f32 / steps);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            set(tile, x as i32 + dx - 1, y as i32 + dy - 1, BONE);
        }
    }
}

fn set(tile: &mut Tile, x: i32, y: i32, color: [u8; 3]) {
    // A negative position becomes a huge one, which `Image::set` drops.
    tile.image.set(x as u32, y as u32, color);
}
