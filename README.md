# Ochre

A very simple 3D editor for low-poly game models and their animations, meant for people who know nothing about 3D and for AI clients working through MCP and a CLI.

## What it does

- Models from simple shapes: boxes, tubes, balls, capsules, cones, planes and turned profiles, with pulling out, insetting, loop cuts, bevel, mirroring, subdividing and smooth shading.
- Skeletons for people and four-legged creatures, with arms and legs that bend smoothly at the joints, and keyframed clips.
- Painting with a brush or by command, and pictures as stickers or repeating fills, without UV editing.
- Everything by hand in the window, and by commands from an AI through MCP or from the command line, which can also render the model to images without a window.
- Export to GLB and FBX.

[examples/character.ochre](examples/character.ochre) is a painted, animated character that an AI built through MCP. Open it in the window to see what a finished project looks like.

## Install

Windows only for now. Build the installer (see [Build](#build) for what it needs):

```sh
npm --prefix app install
npm --prefix app run bundle
```

Run `target/release/bundle/nsis/Ochre_1.0.0_x64-setup.exe`. It installs for the current user into `%LOCALAPPDATA%\Ochre`: the window as `ochre-app.exe` and the command line with the MCP server as `ochre.exe`.

## Use it from an AI

Register the installed `ochre.exe` with Claude Code. In PowerShell:

```powershell
claude mcp add ochre -- "$env:LOCALAPPDATA\Ochre\ochre.exe" mcp
```

Other MCP clients need the same program with the single argument `mcp`, over stdio. Without installing, `cargo build --release -p ochre-cli` puts it at `target/release/ochre.exe`.

Then ask for a model and say where to save the `.ochre` file.

While the window has that file open, changes from the AI or the CLI appear there as they happen and can be undone. They reach the file when you save it in the window.

## Into a game engine

Export to a name ending in `.glb` for Godot, or `.fbx` for Unity, which reads it without extra packages. Both hold the meshes, materials, painted textures, skeleton and clips.

In Unity, two things need a click, and one looks odd:

- Paint and pictures stay inside the FBX file until you take them out: select the model, open the Materials tab, press Extract Textures and choose a folder named `Textures` beside the model.
- Clips do not loop by themselves: on the Animation tab, turn on Loop Time for the ones that should.
- Until a clip plays, the model stands in the first frame of one of its clips, not in its rest pose.

## Memory

Release build 1.0.0 on Windows 11 with the example character (14 painted and bending parts, idle and walk clips). The window is `ochre-app.exe` and the six WebView2 processes it starts.

| State | Private memory |
| --- | --- |
| Empty window | 110 MB |
| Character open | 200 MB |
| Walk clip playing for 1 minute | 320 to 340 MB |
| Walk clip playing for 5 minutes | 350 MB |
| `ochre.exe mcp`, in addition | 2 MB |

Private memory is the private working set, the figure Task Manager shows. Adding up whole working sets gives a much larger figure, because it counts memory the processes share several times.

## Build

Needs Rust, Node.js 22.17 or newer and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm --prefix app install
cargo build --workspace
cargo test --workspace
npm --prefix app run tauri dev
```

## Licence

[GPL-3.0-or-later](LICENSE)
