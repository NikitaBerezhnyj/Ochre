/** What the Rust side says about the open project; see src-tauri/src/document.rs. */
export type Part = {
  name: string;
  material: string;
  color: [number, number, number];
  position: [number, number, number];
  bone: string | null;
  positions: number[];
  normals: number[];
};

export type Document = {
  path: string | null;
  unsaved: boolean;
  canUndo: boolean;
  canRedo: boolean;
  parts: Part[];
};
