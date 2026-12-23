//! Face outlines and ids of one part, drawn over a finished view.

use ochre_core::Surface;

use crate::raster::Tile;

const INK: [u8; 3] = [255, 255, 255];
const PAPER: [u8; 3] = [0, 0, 0];

/// A face showing fewer pixels than this is too thin to be read.
const MIN_PIXELS: usize = 12;

/// Digits 3 wide and 5 high, one bit a pixel, rows from the top.
const DIGITS: [u16; 10] = [
    0b111_101_101_101_111,
    0b010_110_010_010_111,
    0b111_001_111_100_111,
    0b111_001_111_001_111,
    0b101_101_111_001_001,
    0b111_100_111_001_111,
    0b111_100_111_101_111,
    0b111_001_001_001_001,
    0b111_101_111_101_111,
    0b111_101_111_001_111,
];

pub(crate) fn draw(tile: &mut Tile, surfaces: &[Surface], part: &str) {
    let size = tile.image.width as usize;
    let mut visible = vec![Vec::new(); surfaces.len()];
    for (at, face) in tile.faces.iter().enumerate() {
        let Some(face) = *face else { continue };
        if surfaces[face].part != part {
            continue;
        }
        let (x, y) = (at % size, at / size);
        visible[face].push([x as f32, y as f32]);
        // Between two faces of the part one side draws the line; the outer edge needs all four.
        let outside = |at: usize| tile.faces[at].is_none_or(|f| surfaces[f].part != part);
        let edge = (x + 1 < size && tile.faces[at + 1] != Some(face))
            || (y + 1 < size && tile.faces[at + size] != Some(face))
            || (x > 0 && outside(at - 1))
            || (y > 0 && outside(at - size));
        if edge {
            tile.image.pixels[at] = PAPER;
        }
    }

    for (surface, pixels) in surfaces.iter().zip(visible) {
        if pixels.len() < MIN_PIXELS {
            continue;
        }
        let mean: [f32; 2] =
            std::array::from_fn(|a| pixels.iter().map(|p| p[a]).sum::<f32>() / pixels.len() as f32);
        let distance = |p: &[f32; 2]| (p[0] - mean[0]).powi(2) + (p[1] - mean[1]).powi(2);
        // The mean itself may be hidden or outside a concave face.
        let at = pixels
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .expect("there are pixels");
        number(tile, surface.face, at.map(|c| c as u32));
    }
}

/// Writes a number centred on a pixel, on a dark patch.
fn number(tile: &mut Tile, value: u32, [x, y]: [u32; 2]) {
    let scale = (tile.image.width / 256).max(1);
    let text = value.to_string();
    // A blank column or row on every side of the 3 by 5 digits.
    let width = (text.len() as u32 * 4 + 1) * scale;
    let height = 7 * scale;
    let left = x
        .saturating_sub(width / 2)
        .min(tile.image.width.saturating_sub(width));
    let top = y
        .saturating_sub(height / 2)
        .min(tile.image.height.saturating_sub(height));
    for dy in 0..height {
        for dx in 0..width {
            let (column, row) = (dx / scale, dy / scale);
            let lit = column % 4 != 0 && (1..6).contains(&row) && {
                let digit = text.as_bytes()[(column / 4) as usize] - b'0';
                let bit = (5 - row) * 3 + (3 - column % 4);
                DIGITS[digit as usize] >> bit & 1 == 1
            };
            tile.image
                .set(left + dx, top + dy, if lit { INK } else { PAPER });
        }
    }
}
