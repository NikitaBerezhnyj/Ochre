# TODO

## chore: project setup

- [x] chore: set up the workspace and the app skeleton
  - Do: a Cargo workspace with `crates/core` (`ochre-core`), `crates/render`, `crates/export`, `crates/link`, `crates/cli` (binary `ochre`) and a Tauri 2 app in `app/` (SvelteKit, Svelte 5, TypeScript, adapter-static, `ssr = false`, crate `ochre-app`). Remove template demo code. Add the GPL-3.0 text as `LICENSE` (https://www.gnu.org/licenses/gpl-3.0.txt) and a short `README.md`.
  - Done when: the workspace and the app build.
  - Check: `cargo clippy --workspace -- -D warnings`

## feat: project model

- [x] feat: define the project model, commands and undo
  - Do: in `ochre-core`: `Project` (version, materials, parts, skeleton, clips), JSON save and load that rejects dangling references with a clear error, a serde-tagged `Command` enum and an editor with `apply`, `apply_batch` (all or nothing, one undo step), `undo`, `redo`. Commands for materials and parts (add from explicit vertices and faces, rename, delete, duplicate, set transform and material). Skeleton and clip commands come later. Snapshot undo.
  - Done when: a project round-trips, commands undo and redo, a failing batch changes nothing.
  - Check: `cargo test -p ochre-core --test model`

- [x] feat: add the shapes
  - Do: a command per shape in docs/SPEC.md (box, plane, cylinder, cone, sphere, capsule, revolved profile) with size, segment count and position. Outward normals, counter-clockwise faces.
  - Done when: each shape has the expected counts and bounds, closed shapes are closed and their normals point outward.
  - Check: `cargo test -p ochre-core --test shapes`

- [x] feat: add the mesh operations
  - Do: extrude, inset, transform faces or vertices, delete faces, mirror a part across X, bevel, with face selection by id or direction, exactly as docs/SPEC.md defines. Face ids of untouched faces do not change.
  - Done when: each operation produces the expected geometry, closed meshes stay closed, unsupported cases return errors and change nothing.
  - Check: `cargo test -p ochre-core --test mesh_ops`

## feat: AI access

- [x] feat: render a project to images
  - Do: `ochre-render`: CPU rasteriser with depth buffer, flat shading by material colour, floor grid, the views in docs/SPEC.md framed automatically, several views tiled into one PNG, optional face id labels (a tiny built-in digit font is enough).
  - Done when: tests confirm that a known model covers the expected pixels in each view and that nearer faces hide farther ones. Look at a sample PNG yourself.
  - Check: `cargo test -p ochre-render --test render`

- [x] feat: add the ochre CLI
  - Do: `ochre new`, `inspect` (JSON summary with parts, bounds, face ids with normals and centres, on request per part), `apply <file> <json>` (one command or an array as a batch, `-` reads stdin), `render <file> <out.png>`. Errors say what to do instead. Test the built binary through `env!("CARGO_BIN_EXE_ochre")`.
  - Done when: a model can be created, changed, inspected and rendered from the command line.
  - Check: `cargo test -p ochre-cli --test cli`

- [x] feat: add the MCP server
  - Do: `ochre mcp` over stdio with `rmcp`: the tools in docs/SPEC.md except clip rendering and export, which later tasks add. The apply tool's schema documents every command (derive it, so new commands appear by themselves). Renders return image content. State the axis conventions in the server instructions. Add to `README.md` how to register it with `claude mcp add`.
  - Done when: a test drives the server over stdio: create, apply, inspect, render.
  - Check: `cargo test -p ochre-cli --test mcp`

## feat: animation

- [x] feat: add skeletons and binding parts to bones
  - Do: bone commands (add, move, delete, rename, preset `humanoid` and `quadruped` at a given height), bind a part to a bone, pose evaluation in `ochre-core` following the conventions in docs/SPEC.md, bone overlay in the renderer.
  - Done when: rotating a bone moves its parts and descendants to the expected coordinates.
  - Check: `cargo test -p ochre-core --test skeleton`

- [x] feat: add clips and keyframes
  - Do: clip and keyframe commands, easing, looping, pose mirroring, evaluation of a clip at any time.
  - Done when: sampled poses match expected values, including mirrored ones and the loop seam.
  - Check: `cargo test -p ochre-core --test clips`

- [x] feat: render clips as contact sheets
  - Do: contact sheet of evenly spaced frames from a chosen view with a fixed framing across frames; CLI `sheet`; MCP render clip tool returning the image and the frame times.
  - Done when: frames of a moving part differ in the expected direction. Look at a sample sheet yourself.
  - Check: `cargo test -p ochre-render --test sheet`

## feat: GLB export

- [x] feat: export GLB with skeleton and clips
  - Do: `ochre-export` writes GLB: one skinned mesh with a primitive per material, joints named as the bones, clips sampled at 30 fps. A project without a skeleton exports as static meshes. CLI `export`, MCP export tool. The Godot test exports a sample character, runs Godot headless with a script that loads it, asserts bone names, clip names, triangle count and that a bone pose differs between two times, and quits non-zero on any failure. Read the Godot path as docs/SPEC.md says and fail if it is missing. Do not trust the import exit code alone.
  - Done when: Godot loads the file and every assertion passes.
  - Check: `cargo test -p ochre-export --test godot_glb`

## feat: window

- [x] feat: show the project in the window
  - Do: the layout and tokens of docs/design/main-window.md. The project lives in the Rust side of the app; the UI receives evaluated mesh data and draws it with Three.js (orbit, pan, zoom, grid). New, open, save, export, parts list, selection by click, undo and redo with hotkeys.
  - Done when: `npm --prefix app run check` passes and you have run the app, opened a sample project and looked at it.

- [x] feat: edit parts by hand
  - Do: add shapes, delete and duplicate, Move / Turn / Size gizmos, select faces and pull them out by dragging, colour picker for materials, rename, attach to bone. Every change goes through a `Command`; one drag is one undo step.
  - Done when: a simple figure can be built with the mouse alone; verified in the running app.

- [x] feat: pose and animate in the window
  - Do: the Animate view: bone list, rotate gizmo on bones, clip picker, timeline with adding, moving and deleting keyframes, play, loop, mirror pose.
  - Done when: a wave clip can be made with the mouse alone; verified in the running app.

- [x] feat: connect the running app to the CLI and MCP
  - Do: `ochre-link` as in docs/SPEC.md and docs/adr/0001. The app serves the open project; CLI and MCP send commands to it when the file is the open one, else edit the file. A wrong token is refused.
  - Done when: a command applied through the link changes the served project and can be undone; verified live in the app.
  - Check: `cargo test -p ochre-link --test link`

- [x] chore: bundle the MCP server and measure memory
  - Do: ship `ochre.exe` in the app bundle (Tauri sidecar), build the release installer, update `README.md` with install and MCP setup steps. Run the release app with a sample character, record the memory of all its processes in docs/PROGRESS.md and `README.md`, and remove obvious waste if it is far above a few hundred MB.
  - Done when: the installed app and its `ochre.exe mcp` work, and the numbers are recorded.

- [x] feat: edit position, rotation and size in the side panel
  - Do: asked by the user, as in the Unity Inspector. In `app/src/lib/Inspector.svelte` replace the read-only Position with a Transform block: Position, Rotation (degrees) and Scale, each with editable X, Y, Z number fields. Typing a value or dragging the axis letter changes the part through `set_part_transform`; one edit or one drag is one undo step. The fields follow gizmo drags and changes made by the AI. Keep the Move / Turn / Size gizmo tools. Update docs/design/main-window.md.
  - Done when: a part can be moved, turned and resized from the panel alone; verified in the running app and `npm --prefix app run check` passes.

## test: full character

- [x] test: build and animate a character through MCP only
  - Do: act as a user's AI: using only the MCP tools, build a low-poly humanoid with idle and walk clips, look at the renders, export GLB and load it in Godot. Fix every defect, confusing error and missing command that gets in the way. Keep the project as `examples/character.ochre`.
  - Done when: the example looks like a walking character in the contact sheet and passes the Godot assertions.
  - Check: `cargo test -p ochre-export --test godot_glb`

## feat: smooth modelling

- [x] feat: add smooth shading and subdivide
  - Do: a per-part smooth shading setting with a sharp-edge angle, and a `subdivide_part` command (Catmull-Clark, plus a flat mode that only splits faces) with a face count limit and a clear error above it. Both renderers and the GLB export use the resulting normals. MCP gets the commands through `Command`; the window gets a Smooth toggle and a Subdivide button.
  - Done when: a subdivided box is visibly round in a render, stays closed, and Godot imports the normals.
  - Check: `cargo test -p ochre-core --test subdivide`

- [x] feat: add loop cut
  - Do: a `loop_cut` command that splits a ring of quads starting from an edge (given by two vertex ids, or by part axis and position), with a number of cuts. Stops cleanly at non-quad faces; errors change nothing. In the window: a Cut tool that previews the loop under the pointer.
  - Done when: cutting a box or cylinder gives the expected faces and keeps it closed; verified in the running app.
  - Check: `cargo test -p ochre-core --test loop_cut`

## feat: smooth joints

- [x] feat: bend parts smoothly at joints
  - Do: skin weights per vertex (up to 4 bones, normalised) with rigid binding still the default. A command that binds a part to a chain of bones with automatic weights and a blend width, so one continuous arm or leg bends at the elbow or knee. Pose evaluation, both renderers, GLB export and the window (a "Bend smoothly" control in the side panel) use them. Mesh operations keep weights sensible on new vertices. Record the decision in docs/adr/.
  - Done when: a bent limb has no gap or hard fold in a render, and Godot shows the same vertex positions in a pose.
  - Check: `cargo test -p ochre-core --test weights`

## feat: painting

- [x] feat: paint on parts from commands
  - Do: paint is stored as strokes in part space (fill part or faces, brush dabs and lines with colour, radius, softness), so it survives mesh edits; `ochre-core` bakes it into one texture per part with automatic UVs, no UV editor. Commands for painting and clearing, usable by MCP with face ids or 3D points. The CPU renderer and GLB export show the texture. Record the decision in docs/adr/.
  - Done when: painted colours appear at the right places in renders and in Godot, and undo removes one stroke or batch.
  - Check: `cargo test -p ochre-core --test paint`

- [x] feat: paint with a brush in the window
  - Do: a Paint tool with colour, brush size, softness, fill and erase. One drag is one undo step. The Three.js viewport shows the baked texture.
  - Done when: a face with eyes can be painted on a character with the mouse; verified in the running app.

- [x] feat: put imported pictures on parts
  - Do: import a PNG or JPEG and put it on a part without any UV editing: as a sticker placed on a spot (position, size, rotation) or as a repeating fill of a part or faces. It is another kind of paint stroke, so it survives mesh edits and undoes like one. The picture is stored inside the `.ochre` file, scaled down to a sensible limit. Command for CLI and MCP (file path), and in the window an "Add picture" button with dragging and resizing of the sticker. Renders and GLB export include it.
  - Done when: a sticker and a repeating fill show in renders, in Godot and in the running app.
  - Check: `cargo test -p ochre-core --test pictures`

## feat: FBX export

- [ ] feat: export FBX with skeleton and clips
  - Do: binary FBX in `ochre-export` (`fbxcel` writer or own minimal writer) with the content of the GLB export, including normals, skin weights and textures; mind FBX units (centimetres) and axis settings so size and facing match. Add it to CLI, MCP and the window. Test with Godot headless (it imports FBX) with the same assertions plus model height. Then try Unity 6000.6.0f1 in batch mode to check the import and write the result in docs/PROGRESS.md; a licence or batch failure is not a task failure. If correct import cannot be reached, remove the FBX code, state in `README.md` that only GLB is supported (Unity needs the glTFast package), leave a passing test file and finish the task.
  - Done when: Godot imports the FBX correctly, or FBX is cleanly dropped and documented.
  - Check: `cargo test -p ochre-export --test fbx`

## chore: release 1.0

- [ ] chore: prepare release 1.0
  - Do: through MCP only, build a smooth, painted character with bending joints and idle and walk clips, look at the renders, export and load it in Godot; fix every defect that gets in the way. Replace `examples/character.ochre` with it. Set version 1.0.0 everywhere, replace the placeholder app icon with a real one (if `assets/icon/` already holds a finished icon, use it), build the release installer, bring `README.md` up to date.
  - Done when: the installer works and the example passes the Godot assertions.
  - Check: `cargo test --workspace`
