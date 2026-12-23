# Ochre

A very simple 3D editor for low-poly game models and their animations, usable by someone who knows nothing about 3D and by an AI through MCP and a CLI. First editor of the Mordant family. Product details are in docs/SPEC.md and docs/PRODUCT.md, the plan in docs/TODO.md, discoveries in docs/PROGRESS.md, terms in docs/GLOSSARY.md, decisions in docs/adr/.

## Commands
- Build: `cargo build --workspace`
- Test: `cargo test --workspace`
- Lint: `cargo clippy --workspace -- -D warnings` and `cargo fmt --check`
- App: `npm --prefix app install`, `npm --prefix app run tauri dev`, `npm --prefix app run check`
- CLI: `cargo run -p ochre-cli -- <args>`

## Layout
- `crates/core` (`ochre-core`) — project model, commands, undo/redo, mesh operations, skeleton, pose evaluation, file format. No I/O beyond the project file, no drawing.
- `crates/render` (`ochre-render`) — CPU renderer that turns a project into PNG images.
- `crates/export` (`ochre-export`) — GLB and FBX writers.
- `crates/link` (`ochre-link`) — local connection between the running app and the CLI/MCP.
- `crates/cli` (`ochre-cli`) — binary `ochre`, including the MCP server (`ochre mcp`).
- `app/` — SvelteKit (Svelte 5, TypeScript, static SPA) UI with a Three.js viewport; `app/src-tauri` is the Tauri 2 crate `ochre-app`.

## Conventions
- `main` is merged only by the user, or when the user asks. Work happens on `type/description` branches cut from `dev` and merged back into `dev`.
- Commit messages are a Conventional Commit subject only: no body, no trailers, no co-author or AI attribution lines.
- Everything in the repository is English: code, docs, commits, UI text. Chat with the user is Ukrainian.
- The user wants no questions: decide, and record a decision that is hard to reverse in docs/adr/.
- The project changes only by applying `Command` values from `ochre-core` (docs/adr/0001). The UI, CLI and MCP never edit the model directly.
- Mesh and pose evaluation live in `ochre-core`. The two renderers (Rust for the AI, Three.js for the window) only draw its result.
- Tests never need binary assets, a GPU or a window.
- Minimal code: no options, traits or layers without a second real use. Comments only for a non-obvious why.
- Before UI work, read docs/PRODUCT.md and docs/design/main-window.md and load the impeccable skill.
