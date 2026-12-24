import * as THREE from "three";
import { localRadius, partMatrix, round, type Brush, type Drag, type Spot } from "./brush";
import type { Command, Part, Sticker } from "./document";
import { freeName } from "./parts";

/** Which sticker of which part is chosen. */
export type Chosen = { part: string; sticker: string };

/** A drag that places, moves or resizes one sticker. */
export type StickerDrag = Drag & { sticker: string };

export const corners = (sticker: Sticker) => sticker.corners.map((c) => new THREE.Vector3(...c));

/** How wide a sticker is in the model, in metres. */
export const span = (sticker: Sticker) => {
  const [topLeft, topRight] = corners(sticker);
  return topLeft.distanceTo(topRight);
};

/** The topmost sticker under a spot. */
export function stickerAt({ part, point, normal }: Spot) {
  return part.stickers.findLast((sticker) => {
    const [topLeft, topRight, , bottomLeft] = corners(sticker);
    const across = topRight.sub(topLeft);
    const down = bottomLeft.sub(topLeft);
    const at = point.clone().sub(topLeft);
    const facing = across.clone().cross(down).normalize();
    // A stretched part can slant the sides, so both directions are solved together.
    const [aa, ab, bb] = [across.lengthSq(), across.dot(down), down.lengthSq()];
    const [pa, pb] = [at.dot(across), at.dot(down)];
    const size = aa * bb - ab * ab;
    const inside = [(pa * bb - pb * ab) / size, (pb * aa - pa * ab) / size].every((t) => t >= 0 && t <= 1);
    return inside && Math.abs(at.dot(facing)) <= Math.sqrt(Math.max(aa, bb)) / 2 && Math.abs(normal.dot(facing)) > 0.2;
  });
}

const local = (part: Part, point: THREE.Vector3) => point.clone().applyMatrix4(partMatrix(part).invert());

/** Sticks the picture in hand where the pointer is, and drags it on from there. */
export function newSticker(brush: Brush, part: Part): StickerDrag {
  const { name } = part;
  const sticker = freeName("Sticker 1", part.stickers);
  const width = round(Math.max(localRadius(brush.width, partMatrix(part)), 0.0001));
  const commands: Command[] = [];
  function add(spot: Spot | null) {
    if (spot?.part.name !== name) return false;
    const position = local(part, spot.point).toArray().map(round);
    const picture = brush.picture;
    commands[0] = { type: "add_sticker", name, sticker, picture, position, width, face: spot.face };
    return true;
  }
  return { name, sticker, commands, add };
}

/** Drags a sticker by the spot it was taken at. */
export function moveSticker(sticker: Sticker, spot: Spot): StickerDrag {
  const { part } = spot;
  const { name } = part;
  const offset = local(part, spot.point).sub(new THREE.Vector3(...sticker.centre));
  const commands: Command[] = [];
  function add(to: Spot | null) {
    if (to?.part.name !== name) return false;
    const position = local(part, to.point).sub(offset).toArray().map(round);
    commands[0] = { type: "set_sticker", name, sticker: sticker.name, position, face: to.face };
    return true;
  }
  return { name, sticker: sticker.name, commands, add };
}

/** `ratio` is the new width of a sticker in its old one. */
export function sizeSticker(part: string, sticker: Sticker, ratio: number): Command {
  const width = round(Math.max(sticker.width * ratio, 0.001));
  return { type: "set_sticker", name: part, sticker: sticker.name, width };
}
