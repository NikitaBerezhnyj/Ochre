import * as THREE from "three";
import type { Command, Part, Vector } from "./document";

export type Brush = {
  mode: "brush" | "fill" | "erase" | "picture";
  color: Vector;
  /** In metres. */
  radius: number;
  softness: number;
  /** The picture in hand. */
  picture: string | null;
  /** Whether a picture repeats over faces, rather than sticking to one spot. */
  repeat: boolean;
  /** Of a new sticker and of one repeat, in metres. */
  width: number;
  tile: number;
};

/** What one drag over a part does. */
export type Drag = {
  name: string;
  commands: Command[];
  /** Takes what is under the pointer and says whether the commands changed. */
  add: (spot: Spot | null, travel: number) => boolean;
};

/** What the pointer is over while painting. */
export type Spot = {
  part: Part;
  face: number;
  /** In model space, like the normal of the face. */
  point: THREE.Vector3;
  normal: THREE.Vector3;
};

/** From the axes of a part, which its paint is kept in, to model space. */
export function partMatrix({ position, rotation, scale }: Part) {
  const [x, y, z] = rotation.map(THREE.MathUtils.degToRad);
  return new THREE.Matrix4().compose(
    new THREE.Vector3(...position),
    new THREE.Quaternion().setFromEuler(new THREE.Euler(x, y, z, "ZYX")),
    new THREE.Vector3(...scale),
  );
}

/** A stretched part has no single scale, so the middle of the three stands for it. */
export const localRadius = (radius: number, matrix: THREE.Matrix4) => radius / Math.cbrt(Math.abs(matrix.determinant()));

export const round = (value: number) => +value.toFixed(4);

/** A size in metres, as a command on the paint of a part takes it. */
export const localSize = (metres: number, matrix: THREE.Matrix4) => round(Math.max(localRadius(metres, matrix), 0.0001));

/** The rim of the brush on a face, in model space, shaped as it will paint. */
export function brushRim({ part, point, normal }: Spot, radius: number) {
  const matrix = partMatrix(part);
  const middle = point.clone().applyMatrix4(matrix.clone().invert());
  const facing = normal.clone().applyMatrix3(new THREE.Matrix3().setFromMatrix4(matrix).transpose()).normalize();
  const turn = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), facing);
  const reach = localRadius(radius, matrix);
  return Array.from({ length: 48 }, (_, i) => {
    const angle = (i / 48) * 2 * Math.PI;
    return new THREE.Vector3(Math.cos(angle) * reach, Math.sin(angle) * reach, 0)
      .applyQuaternion(turn)
      .add(middle)
      .applyMatrix4(matrix);
  });
}

/** The commands of one drag over one part. */
export function createStroke(brush: Brush, part: Part): Drag {
  const { name } = part;
  const commands: Command[] = [];
  const matrix = partMatrix(part);
  const inverse = matrix.clone().invert();
  const radius = localSize(brush.radius, matrix);
  const tile = localSize(brush.tile, matrix);
  const filled: number[] = [];
  /** The line being drawn, and where the pointer was last on it. */
  let line: { points: number[][]; seen: THREE.Vector3 } | null = null;

  /** `travel` is how far apart two spots on one surface can be after the pointer's last step. */
  function add(spot: Spot | null, travel: number) {
    // Off the part the line stops, so that it never runs across the gap.
    if (spot?.part.name !== name) {
      line = null;
      return false;
    }
    if (brush.mode === "fill" || brush.mode === "picture") {
      if (filled.includes(spot.face)) return false;
      filled.push(spot.face);
      commands[0] =
        brush.mode === "fill"
          ? { type: "paint_fill", name, color: brush.color, faces: filled }
          : { type: "paint_picture", name, picture: brush.picture, width: tile, faces: filled };
      return true;
    }
    const at = spot.point.clone().applyMatrix4(inverse).toArray().map(round);
    // A jump in depth, as from a nose to the cheek behind it, starts a new line too.
    if (line && spot.point.distanceTo(line.seen) <= brush.radius + travel) {
      line.seen = spot.point;
      const last = line.points.at(-1)!;
      if (Math.hypot(...at.map((c, i) => c - last[i])) < radius / 4) return false;
      line.points.push(at);
      return true;
    }
    line = { points: [at], seen: spot.point };
    const paint = brush.mode === "erase" ? { type: "erase_brush" } : { type: "paint_brush", color: brush.color };
    commands.push({ ...paint, name, points: line.points, radius, softness: brush.softness });
    return true;
  }

  return { name, commands, add };
}
