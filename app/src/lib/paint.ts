import { invoke } from "@tauri-apps/api/core";
import type { Part } from "./document";

let known = new Map<string, Uint8Array>();

/** Gives each painted part its pixels, asking only for those not fetched before. */
export async function loadPaint(parts: Part[]) {
  const next = new Map<string, Uint8Array>();
  await Promise.all(
    parts.map(async (part) => {
      if (!part.paint) return;
      // A later change may have dropped the texture, and then its own parts follow.
      part.image =
        known.get(part.paint) ??
        (await invoke<ArrayBuffer>("texture", { paint: part.paint }).then(
          (pixels) => new Uint8Array(pixels),
          () => undefined,
        ));
      if (part.image) next.set(part.paint, part.image);
    }),
  );
  known = next;
}
