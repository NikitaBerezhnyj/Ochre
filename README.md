# Ochre

A very simple 3D editor for low-poly game models and their animations, meant for people who know nothing about 3D and for AI clients working through MCP and a CLI.

Early development: models can be built, rendered, given keyframed clips, checked as contact sheets and exported to GLB through the command line and MCP, and in the window parts can be edited and bones posed into clips by hand. The plan is in [docs/TODO.md](docs/TODO.md).

## Use it from an AI

Build the `ochre` binary and register it with Claude Code, giving its full path:

```sh
cargo build --release -p ochre-cli
claude mcp add ochre -- "C:/path/to/Ochre/target/release/ochre.exe" mcp
```

Then ask for a model and say where to save the `.ochre` file.

While the window has that file open, changes from the AI or the CLI appear there as they happen and can be undone. They reach the file when you save it in the window.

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
