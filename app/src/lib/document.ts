/** What the Rust side says about the open project; see src-tauri/src/document.rs. */
export type Vector = [number, number, number];

export type Part = {
  name: string;
  material: string;
  color: Vector;
  position: Vector;
  rotation: Vector;
  scale: Vector;
  bone: string | null;
  /** The parts that name the same group are selected together. */
  group: string | null;
  /** The chain a smoothly bending part follows, from the top down; empty otherwise. */
  bends: string[];
  /** For a bending part, four bone indices and their shares for each corner. */
  joints: number[];
  weights: number[];
  /** The sharp angle of a smoothly shaded part. */
  smooth: number | null;
  positions: number[];
  normals: number[];
  /** The face id of each triangle. */
  faces: number[];
  /** Names the texture of a painted part. */
  paint: string | null;
  /** Where each corner is on the texture. */
  uvs: number[];
  /** The topmost last. */
  stickers: Sticker[];
  /** The RGBA pixels of the texture, filled in by `loadPaint`. */
  image?: Uint8Array;
};

export type Sticker = {
  name: string;
  /** In the part's own units. */
  width: number;
  rotation: number;
  /** In the part's own axes. */
  centre: Vector;
  /** In model space: top left, top right, bottom right, bottom left. */
  corners: Vector[];
};

export type Material = { name: string; color: Vector };

export type Bone = { name: string; parent: string | null; head: Vector };

export type BonePose = { rotation: Vector; translation: Vector };

/** Bones by name; those left out are at rest. */
export type Pose = Record<string, BonePose>;

export type Keyframe = { time: number; easing: string; pose: Pose };

export type Clip = { name: string; length: number; loop: boolean; keyframes: Keyframe[] };

/** A moment of a clip, with one 4x4 column-major matrix per bone. */
export type Posed = { pose: Pose; matrices: number[][] };

export type Document = {
  path: string | null;
  unsaved: boolean;
  canUndo: boolean;
  canRedo: boolean;
  parts: Part[];
  materials: Material[];
  bones: Bone[];
  clips: Clip[];
  /** The names of the imported pictures. */
  pictures: string[];
};

/** A loop cut that could be made: the edge it starts from and the line it would draw. */
export type Loop = { edge: [number, number]; lines: number[] };

/** A `Command` of ochre-core. */
export type Command = { type: string; [field: string]: unknown };
