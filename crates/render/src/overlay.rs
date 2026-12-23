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
            // An endless bias puts the line in front of everything.
            tile.line(parent.head, bone.head, f32::NEG_INFINITY, BONE);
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
                // A negative position becomes a huge one, which `set` drops.
                let (px, py) = (x as i32 + dx, y as i32 + dy);
                tile.image.set(px as u32, py as u32, color);
            }
        }
    }
}
