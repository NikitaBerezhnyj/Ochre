# Ochre

## Goal
Release 1.0 includes smooth modelling, smooth joints and painting.

Blender is heavy on memory, hard to use by hand for a beginner, and its MCP add-ons are fragile. Ochre is a small editor where a person with no 3D knowledge and an AI make low-poly game models, mostly characters and creatures, animate them and take them into Godot or Unity.

Finished for this round: through MCP alone an AI builds a low-poly character with a walk clip and checks it by looking at rendered images; the user opens the same project in the window, fixes it by hand and exports a GLB that plays in Godot.

## Features
- Project: one `.ochre` JSON file holding materials, parts, skeleton and clips.
- Parts: named meshes with a transform, a material and optionally one bone. Polygon faces with ids that stay stable across edits.
- Shapes: box, plane, cylinder, cone, sphere, capsule, and a profile revolved around the Y axis.
- Mesh operations: extrude, inset, move/rotate/scale faces or vertices, delete faces, mirror a part across X, bevel. Faces are chosen by id or by direction (`+x`, `-x`, `+y`, `-y`, `+z`, `-z`: faces whose normal is closest to it). Bevel is one-segment chamfer of all edges of a closed convex part; anything else returns a clear error.
- Materials: name, base colour, roughness, metallic.
- Groups: parts share a group name and are selected and moved together (docs/adr/0007).
- Scenes: the parts of another project are copied in as one group, without its skeleton and clips.
- Undo and redo for every change; a batch of commands is one step and applies entirely or not at all.
- Skeleton: named bones with a parent and a head position. Presets `humanoid` (Hips, Spine, Chest, Neck, Head, UpperArm, LowerArm, Hand, UpperLeg, LowerLeg, Foot) and `quadruped`, scaled to a given height; left and right bones end in `_L` and `_R`.
- Clips: name, length in seconds, loop flag, keyframes holding a whole or partial pose, easing (linear, ease in-out, step). Pose mirroring swaps left and right.
- Smooth modelling: smooth shading with a sharp-edge angle, subdivide, loop cut.
- Smooth joints: a part can bend across a chain of bones with automatic skin weights (up to 4 per vertex).
- Painting: colours painted on parts by brush or by command, baked to a texture with automatic UVs. Imported PNG or JPEG pictures go on as stickers or repeating fills.
- Images: front, back, left, right, top and three-quarter views, several in one sheet, optional bone overlay and face ids. A clip renders as a contact sheet of frames from a chosen view. No window is needed.
- MCP (`ochre mcp`, stdio): few tools — create or open, inspect, apply a command batch, render, render clip, export. Renders return images. Command shapes are described in the tool schema so an AI can work without reading documentation. With the app open on that project, changes appear live and join its undo history; otherwise the file is edited.
- CLI: `ochre new|inspect|apply|render|sheet|export|mcp`.
- Window: add shapes, select parts and faces, one by one or with a box, move/rotate/scale with gizmos, extrude by dragging, colour, undo/redo, pose bones, edit keyframes on a timeline, play clips, open, save, export. Plain words and a tooltip on every control.
- Export: GLB with mesh, materials, skeleton and clips, imported correctly by Godot. FBX with the same content for Unity; if it cannot be made to import correctly, it is left out.

## Conventions of the model
- Metres. Right-handed, Y up. Models face +Z, so the model's own left is +X.
- Every bone's rest orientation is the model axes. A pose rotation is in degrees about the parent's X, then Y, then Z axis. For a limb hanging down, negative X swings it forward.
- Mirroring a pose swaps `_L` and `_R`, keeps X rotation and negates Y and Z rotation and X translation.
- Parts are bound rigidly: each vertex has weight 1.0 on one bone, exported as one skinned mesh unless a part is set to bend smoothly.

## Out of scope
Sculpting, UV editing, node materials, manual weight painting, IK, physics, film rendering, importing other formats, Unreal, chat inside the app, Alizarin changes and shared libraries with it.

## Technical decisions
- Rust core, Tauri 2 window, SvelteKit UI, Three.js viewport. Same stack as Alizarin.
- AI images come from a small CPU rasteriser, so they need no window or GPU (docs/adr/0002).
- MCP with the official `rmcp` crate, shipped inside the app bundle: nothing to install into the editor.
- Live link: the app listens on 127.0.0.1, random port, with a token in a discovery file under `%LOCALAPPDATA%\Ochre` on Windows and `$XDG_DATA_HOME/Ochre` or `~/.local/share/Ochre` on Linux.
- Snapshot undo and direct mesh editing, no parametric history.
- Clips are sampled at 30 fps on export, which covers easing.
- Licence GPL-3.0-or-later.

## Environment
Windows 11 for development; releases are built for Windows and Linux (deb, rpm, AppImage). There is no macOS build: a Tauri app cannot be built for macOS from Linux. Godot 4.7.2 at `C:\Program Files\Godot\Godot_v4.7.2-stable_win64_console.exe` (override with the `GODOT` variable). Unity 6000.6.0f1 under `C:\Program Files\Unity\Hub\Editor\`.
