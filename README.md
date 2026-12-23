# Ochre

A very simple 3D editor for low-poly game models and their animations, meant for people who know nothing about 3D and for AI clients working through MCP and a CLI.

Early development: the project skeleton builds, but there are no editing features yet. The plan is in [docs/TODO.md](docs/TODO.md).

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
