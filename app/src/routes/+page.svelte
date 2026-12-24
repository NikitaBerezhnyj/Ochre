<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import type { Command, Document, Part, Vector } from "../lib/document";
  import Inspector from "../lib/Inspector.svelte";
  import { addShape, duplicatePart, shapes } from "../lib/parts";
  import { createViewport, type Tool } from "../lib/viewport";

  let current = $state.raw<Document>({
    path: null,
    unsaved: false,
    canUndo: false,
    canRedo: false,
    parts: [],
    materials: [],
    bones: [],
  });
  let selected = $state<string | null>(null);
  let tool = $state<Tool>("move");
  /** Chosen faces of the selected part, for pulling out. */
  let faces = $state.raw<number[]>([]);
  let notice = $state<{ text: string; failed: boolean } | null>(null);
  let busy = false;
  let stage: HTMLElement;
  let viewport = $state.raw<ReturnType<typeof createViewport>>();

  const part = $derived(current.parts.find((p) => p.name === selected));
  const drawable = $derived(current.parts.some((p) => p.positions.length > 0));
  const title = $derived(current.path ? fileName(current.path) : "Untitled");
  const tools: { tool: Tool; label: string; tip: string; hint: string }[] = [
    { tool: "move", label: "Move", tip: "Move the selected part (1)", hint: "Drag an arrow to move it." },
    { tool: "turn", label: "Turn", tip: "Turn the selected part (2)", hint: "Drag a ring to turn it." },
    { tool: "size", label: "Size", tip: "Stretch or shrink the selected part (3)", hint: "Drag a handle to resize it; the middle one keeps its proportions." },
    { tool: "pull", label: "Pull out", tip: "Pull faces out, or push them in (extrude) (4)", hint: "" },
  ];
  const hint = $derived(
    !current.parts.length
      ? "Add a shape on the left, or open a project with Ctrl+O."
      : tool === "pull"
        ? faces.length
          ? "Drag a highlighted face to pull it out or push it in. Shift-click adds more faces."
          : "Click a face of a part to choose it."
        : part
          ? `“${part.name}” is selected. ${tools.find((t) => t.tool === tool)!.hint}`
          : "Click a part to select it. Drag to turn the view, right-drag to move it, scroll to zoom.",
  );

  const projects = [{ name: "Ochre project", extensions: ["ochre"] }];

  $effect(() => viewport?.show(current.parts));
  $effect(() => viewport?.select(part, tool === "pull" ? faces : [], tool));

  onMount(() => {
    const created = createViewport(stage, {
      pick: choose,
      pullAxis,
      preview,
      commit: (commands) => {
        if (commands) return void change(commands);
        previewEnded();
        viewport?.restore(current.parts);
      },
    });
    viewport = created;
    run(async () => load(await invoke<Document>("view")));
    return () => created.dispose();
  });

  function fileName(path: string) {
    return path.split(/[\\/]/).pop()!;
  }

  function choose(name: string | null, face: number | null = null, add = false) {
    if (tool !== "pull" || face === null) faces = [];
    else if (name !== selected || !add) faces = [face];
    else faces = faces.includes(face) ? faces.filter((f) => f !== face) : [...faces, face];
    selected = name;
    notice = null;
  }

  function pickTool(next: Tool) {
    tool = next;
    if (next !== "pull") faces = [];
  }

  async function pullAxis(part: string, faces: number[], face: number) {
    try {
      return await invoke<Vector>("pull_axis", { part, faces, face });
    } catch (error) {
      notice = { text: String(error), failed: true };
      return null;
    }
  }

  function update(next: Document) {
    current = next;
    const kept = next.parts.find((p) => p.name === selected);
    if (!kept) selected = null;
    faces = faces.filter((face) => kept?.faces.includes(face));
  }

  /** For a different project, which is looked at afresh. */
  function load(next: Document) {
    selected = null;
    faces = [];
    update(next);
    viewport?.show(next.parts);
    viewport?.frame();
  }

  /** One action at a time, so that a held hotkey cannot stack dialogs. */
  async function run(action: () => Promise<string | void>) {
    if (busy) return;
    busy = true;
    notice = null;
    try {
      const done = await action();
      if (done) notice = { text: done, failed: false };
    } catch (error) {
      notice = { text: String(error), failed: true };
    } finally {
      busy = false;
    }
  }

  const newProject = () => run(async () => load(await invoke<Document>("new_project")));

  const openProject = () =>
    run(async () => {
      const path = await open({ filters: projects });
      if (path) load(await invoke<Document>("open", { path }));
    });

  const saveProject = (choosePath = false) =>
    run(async () => {
      let path: string | null = null;
      if (choosePath || !current.path) {
        path = await save({ filters: projects, defaultPath: current.path ?? "model.ochre" });
        if (!path) return;
      }
      update(await invoke<Document>("save", { path }));
      return `Saved ${fileName(current.path!)}`;
    });

  const exportModel = () =>
    run(async () => {
      if (!drawable) return;
      const path = await save({
        filters: [{ name: "GLB model", extensions: ["glb"] }],
        defaultPath: (current.path ?? "model.ochre").replace(/\.ochre$/i, "") + ".glb",
      });
      if (!path) return;
      await invoke("export", { path });
      return `Exported ${fileName(path)}`;
    });

  const step = (command: "undo" | "redo") => run(async () => update(await invoke<Document>(command)));

  /** Applies the commands as one undo step. `then` runs before the new project is looked at. */
  async function change(commands: Command[], then?: () => void) {
    previewEnded();
    notice = null;
    try {
      const next = await invoke<Document>("apply", { commands });
      then?.();
      update(next);
    } catch (error) {
      viewport?.restore(current.parts);
      notice = { text: String(error), failed: true };
    }
  }

  let wanted: Command[] | null = null;
  let asking = false;
  let generation = 0;

  /** Shows what the commands would do. Only the latest is worth asking for. */
  async function preview(commands: Command[]) {
    wanted = commands;
    if (asking) return;
    asking = true;
    while (wanted) {
      const next: Command[] = wanted;
      const asked = generation;
      wanted = null;
      try {
        const parts = await invoke<Part[]>("preview", { commands: next });
        if (asked === generation) {
          viewport?.show(parts);
          notice = null;
        }
      } catch (error) {
        if (asked === generation) notice = { text: String(error), failed: true };
      }
    }
    asking = false;
  }

  /** A preview that answers after this is out of date. */
  function previewEnded() {
    generation++;
    wanted = null;
  }

  function renamed(from: string, to: string) {
    if (selected === from) selected = to;
  }

  function add(shape: (typeof shapes)[number]) {
    const made = addShape(current, shape, part);
    change(made.commands, () => choose(made.name));
  }

  function duplicate() {
    if (!part) return;
    const made = duplicatePart(current, part);
    change(made.commands, () => choose(made.name));
  }

  function remove() {
    if (part) change([{ type: "delete_part", name: part.name }]);
  }

  function hotkey(event: KeyboardEvent) {
    // Nothing else may change the project under a drag.
    if (viewport?.dragging()) {
      event.preventDefault();
      if (event.code === "Escape") viewport.cancel();
      return;
    }
    // A text field keeps its own Delete, Esc and undo.
    const typing = event.target instanceof HTMLInputElement && event.target.type !== "color";
    if (typing && !["KeyS", "KeyO", "KeyN"].includes(event.code)) return;
    if (event.code === "Escape") {
      if (faces.length) faces = [];
      else choose(null);
      return;
    }
    // With faces chosen, Delete would be expected to remove those, not the part.
    if (event.code === "Delete") return void (faces.length || remove());
    const picked = tools[["Digit1", "Digit2", "Digit3", "Digit4"].indexOf(event.code)];
    if (picked && !event.ctrlKey) return void pickTool(picked.tool);
    if (!event.ctrlKey || event.altKey) return;
    // `code` names the physical key, so these work in any keyboard language.
    const action = {
      KeyD: duplicate,
      KeyN: newProject,
      KeyO: openProject,
      KeyS: () => saveProject(event.shiftKey),
      KeyZ: () => step(event.shiftKey ? "redo" : "undo"),
      KeyY: () => step("redo"),
    }[event.code];
    if (!action) return;
    event.preventDefault();
    action();
  }

  function css(color: [number, number, number]) {
    return `rgb(${color.map((c) => Math.round(c * 255)).join(" ")})`;
  }
</script>

<svelte:window onkeydown={hotkey} />

<div class="app">
  <header class="card">
    <button title="Start an empty project (Ctrl+N)" onclick={newProject}>New</button>
    <button title="Open a project (Ctrl+O)" onclick={openProject}>Open</button>
    <button title="Save the project (Ctrl+S, or Ctrl+Shift+S to choose another file)" onclick={() => saveProject()}>
      Save
    </button>
    <button title="Make a GLB file for a game engine" disabled={!drawable} onclick={exportModel}>Export</button>
    <span class="gap"></span>
    <button title="Take back the last change (Ctrl+Z)" disabled={!current.canUndo} onclick={() => step("undo")}>
      Undo
    </button>
    <button title="Bring the change back (Ctrl+Y)" disabled={!current.canRedo} onclick={() => step("redo")}>
      Redo
    </button>
    <h1 title={current.path ?? "Not saved to a file yet"}>
      {title}{#if current.unsaved}<span class="unsaved">, unsaved changes</span>{/if}
    </h1>
  </header>

  <nav class="card" aria-label="Parts">
    <h2>Add</h2>
    <div class="shapes">
      {#each shapes as shape (shape.command)}
        <button title={shape.tip} onclick={() => add(shape)}>{shape.label}</button>
      {/each}
    </div>
    <h2>Parts</h2>
    {#if current.parts.length}
      <ul>
        {#each current.parts as p (p.name)}
          <li>
            <button
              class="part"
              aria-pressed={p.name === selected}
              title="Select {p.name}"
              onclick={() => choose(p.name)}
            >
              <span class="swatch" style:background={css(p.color)}></span>
              <span class="name">{p.name}</span>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p>No parts yet.</p>
    {/if}
  </nav>

  <main class="card" bind:this={stage}>
    <div class="tools" role="toolbar" aria-label="Tools">
      {#each tools as t (t.tool)}
        <button title={t.tip} aria-pressed={tool === t.tool} onclick={() => pickTool(t.tool)}>{t.label}</button>
      {/each}
    </div>
    {#if !current.parts.length}
      <p class="empty">Add a shape, or ask your AI to make one</p>
    {/if}
  </main>

  <aside class="card" aria-label="Selection">
    {#if part}
      <Inspector document={current} {part} {change} {preview} {renamed} {duplicate} {remove} />
    {:else}
      <p>Select a part to see its name, position, colour and bone.</p>
    {/if}
  </aside>

  <footer role="status" class={{ failed: notice?.failed }}>{notice?.text ?? hint}</footer>
</div>

<style>
  :global(:root) {
    --ground: #070605;
    --surface: #100e0b;
    --raised: #1a1712;
    --high: #2a251d;
    --text: #f3f0ea;
    --muted: #aca59a;
    --accent: #d0902f;
    --error: #e5604d;
    color-scheme: dark;
    scrollbar-color: var(--high) transparent;
  }

  :global(body) {
    margin: 0;
    overflow: hidden;
    background: var(--ground);
    color: var(--text);
    font:
      13px "Segoe UI Variable Text",
      "Segoe UI Variable",
      "Segoe UI",
      sans-serif;
    font-variant-numeric: tabular-nums;
    user-select: none;
  }

  :global(::selection) {
    background: var(--high);
  }

  .app {
    display: grid;
    grid-template: auto minmax(0, 1fr) auto / 232px minmax(0, 1fr) 256px;
    gap: 8px;
    height: 100vh;
    box-sizing: border-box;
    padding: 8px 8px 0;
  }

  .card {
    border-radius: 14px;
    background: var(--surface);
  }

  header {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px;
  }

  .gap {
    width: 16px;
  }

  h1 {
    margin: 0 10px 0 auto;
    overflow: hidden;
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    color: var(--muted);
    font-weight: 400;
  }

  :global(button) {
    min-width: 34px;
    min-height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 10px;
    background: var(--raised);
    color: inherit;
    font: inherit;
  }

  :global(button:hover:enabled) {
    background: var(--high);
  }

  :global(button:active:enabled) {
    background: #383126;
  }

  :global(button:disabled) {
    background: transparent;
    color: #6f695f;
  }

  :global(button:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: -2px;
  }

  nav,
  aside {
    overflow-y: auto;
    padding: 12px 8px;
  }

  h2 {
    margin: 0 8px 8px;
    font-size: 15px;
    font-weight: 600;
  }

  nav p,
  aside p {
    margin: 0 8px;
    color: var(--muted);
    line-height: 1.5;
  }

  .shapes {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    margin: 0 8px 16px;
  }

  ul {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .part {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 0 10px;
    background: transparent;
    text-align: left;
  }

  .tools {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 1;
    display: flex;
    gap: 4px;
  }

  .tools button[aria-pressed="true"],
  .part[aria-pressed="true"],
  .part[aria-pressed="true"]:hover {
    background: var(--high);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .swatch {
    display: inline-block;
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px rgb(243 240 234 / 0.25);
    vertical-align: -2px;
  }

  main {
    position: relative;
    overflow: hidden;
  }

  main :global(canvas) {
    position: absolute;
    inset: 0;
    display: block;
    touch-action: none;
  }

  .empty {
    position: absolute;
    inset: 45% 24px auto;
    z-index: 1;
    margin: 0;
    color: var(--muted);
    font-size: 15px;
    text-align: center;
    pointer-events: none;
  }

  footer {
    grid-column: 1 / -1;
    padding: 0 8px 8px;
    overflow: hidden;
    color: var(--muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  footer.failed {
    color: var(--error);
    user-select: text;
    white-space: normal;
  }
</style>
