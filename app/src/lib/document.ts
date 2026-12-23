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
  positions: number[];
  normals: number[];
  /** The face id of each triangle. */
  faces: number[];
};

export type Material = { name: string; color: Vector };

export type Document = {
  path: string | null;
  unsaved: boolean;
  canUndo: boolean;
  canRedo: boolean;
  parts: Part[];
  materials: Material[];
  bones: string[];
};

/** A `Command` of ochre-core. */
export type Command = { type: string; [field: string]: unknown };
