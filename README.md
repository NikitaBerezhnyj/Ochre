# Ochre

<p align="center">
    <img src="assets/icon/icon.png" alt="Ochre icon" width="128">
</p>

A very simple 3D editor for low-poly game models and their animations, meant for people who know nothing about 3D and for AI clients working through MCP and a CLI.

## Overview

A person and an AI work on the same `.ochre` project. What the mouse can do, the AI can do, both share one undo history, and the AI can render the model to images to check its own work. The finished model goes into Godot or Unity.

Ochre is the first editor of the Mordant family. It runs on Windows and Linux.

## Features

- Models from simple shapes: boxes, tubes, balls, capsules, cones, planes and turned profiles, with pulling out, insetting, loop cuts, bevel, mirroring, subdividing and smooth shading.
- Several parts can be selected, by clicking or with a box, and moved, turned, resized, duplicated or deleted together. Parts can be kept in named groups.
- A scene can be put together from models made earlier: each arrives as a group, without its skeleton and clips.
- Skeletons for people and four-legged creatures, with arms and legs that bend smoothly at the joints, and keyframed clips.
- Painting with a brush or by command, and pictures as stickers or repeating fills, without UV editing.
- Everything by hand in the window, and by commands from an AI through MCP or from the command line, which can also render images without a window.
- Export to GLB and FBX with meshes, materials, painted textures, skeleton and clips.

## Technologies Used

- Rust for the model, the renderer, the exporters, the command line and the MCP server (`rmcp`).
- Tauri 2 for the window.
- SvelteKit with Svelte 5 and TypeScript for the interface, Three.js for the 3D view, Lucide for the icons.

## Getting Started

To get started with Ochre, take an archive from the Releases page of the repository and unpack it.

**Windows.** Run `Ochre_1.0.0_x64-setup.exe` from the `windows-setup` archive. It installs for the current user into `%LOCALAPPDATA%\Ochre`: the window as `ochre-app.exe` and the command line with the MCP server as `ochre.exe`. The installer is not signed, so SmartScreen may ask you to confirm.

**Linux** (x86_64, Ubuntu 24.04, Debian 13 or as new):

- `linux-deb`: `sudo apt install ./Ochre_1.0.0_amd64.deb`
- `linux-rpm`: `sudo dnf install ./Ochre-1.0.0-1.x86_64.rpm`
- `linux-appimage`: make `Ochre_1.0.0_amd64.AppImage` executable and run it. For MCP or the command line, also take `ochre` from the `linux-cli` archive.

The packages install the window as `ochre-app` and the command line with the MCP server as `ochre`.

To build it yourself, install Rust, Node.js 22.17 or newer and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/), then:

```sh
npm --prefix app install
npm --prefix app run bundle
```

The packages appear under `target/release/bundle`.

To work on Ochre itself:

```sh
npm --prefix app install
cargo build --workspace
cargo test --workspace
npm --prefix app run tauri dev
```

The export tests run Godot 4.7; set `GODOT` to its executable (on Windows the console one) if it is not in `C:\Program Files\Godot`.

## Usage

Once the project is running, you can:

1. Press Add to make a shape and shape it with the tools on the left of the view.
2. Switch to Animate to add a skeleton and keyframed clips.
3. Export to a name ending in `.glb` for Godot, or `.fbx` for Unity, which reads it without extra packages.

### From an AI

Register the installed `ochre.exe` with Claude Code. In PowerShell:

```powershell
claude mcp add ochre -- "$env:LOCALAPPDATA\Ochre\ochre.exe" mcp
```

On Linux, after installing a package:

```sh
claude mcp add ochre -- ochre mcp
```

Other MCP clients need the same program with the single argument `mcp`, over stdio. Without installing, `cargo build --release -p ochre-cli` puts it at `target/release/ochre.exe`.

Then ask for a model and say where to save the `.ochre` file. While the window has that file open, changes from the AI or the CLI appear there as they happen and can be undone. They reach the file when you save it in the window.

### In Unity

Two things need a click, and one looks odd:

- Paint and pictures stay inside the FBX file until you take them out: select the model, open the Materials tab, press Extract Textures and choose a folder named `Textures` beside the model.
- Clips do not loop by themselves: on the Animation tab, turn on Loop Time for the ones that should.
- Until a clip plays, the model stands in the first frame of one of its clips, not in its rest pose.

### Examples

- [examples/character.ochre](examples/character.ochre): a painted, animated character that an AI built through MCP.
- [examples/beach](examples/beach): a small platformer set with a monster and its beach.

### Memory

Release build 1.0.0 on Windows 11 with the example character (14 painted and bending parts, idle and walk clips). The window is `ochre-app.exe` and the six WebView2 processes it starts.

| State                           | Private memory |
| ------------------------------- | -------------- |
| Empty window                    | 110 MB         |
| Character open                  | 200 MB         |
| Walk clip playing for 1 minute  | 320 to 340 MB  |
| Walk clip playing for 5 minutes | 350 MB         |
| `ochre.exe mcp`, in addition    | 2 MB           |

Private memory is the private working set, the figure Task Manager shows. Adding up whole working sets gives a much larger figure, because it counts memory the processes share several times.

## License & Community Guidelines

- [License](LICENSE) — project license.
- [Code of Conduct](CODE_OF_CONDUCT.md) — expected behavior for contributors.
- [Contributing Guide](CONTRIBUTING.md) — how to help the project.
- [Security Policy](SECURITY.md) — reporting security issues.
