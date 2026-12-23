<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import type { Command, Document } from "../lib/document";
  import { addShape, duplicatePart, shapes } from "../lib/parts";
  import { createViewport } from "../lib/viewport";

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
  let notice = $state<{ text: string; failed: boolean } | null>(null);
  let busy = false;
  let stage: HTMLElement;
  let viewport = $state.raw<ReturnType<typeof createViewport>>();

  const part = $derived(current.parts.find((p) => p.name === selected));
  const drawable = $derived(current.parts.some((p) => p.positions.length > 0));
  const title = $derived(current.path ? fileName(current.path) : "Untitled");
  const hint = $derived(
    !current.parts.length
      ? "Add a shape on the left, or open a project with Ctrl+O."
      : part
        ? `“${part.name}” is selected. Press Esc or click empty space to let it go.`
        : "Click a part to select it. Drag to turn the view, right-drag to move it, scroll to zoom.",
  );

  const projects = [{ name: "Ochre project", extensions: ["ochre"] }];

  $effect(() => viewport?.show(current.parts));
  $effect(() => {
    // Showing new meshes drops the old outline.
    void current;
    viewport?.select(selected);
  });

  onMount(() => {
    const created = createViewport(stage, choose);
    viewport = created;
    run(async () => load(await invoke<Document>("view")));
    return () => created.dispose();
  });

  function fileName(path: string) {
    return path.split(/[\\/]/).pop()!;
  }

  function choose(name: string | null) {
    selected = name;
    notice = null;
  }

  function update(next: Document) {
    current = next;
    if (!next.parts.some((p) => p.name === selected)) selected = null;
  }

  /** For a different project, which is looked at afresh. */
  function load(next: Document) {
    selected = null;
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

  /** Applies the commands as one undo step, then selects what they made. */
  async function change(commands: Command[], select = selected) {
    notice = null;
    try {
      const next = await invoke<Document>("apply", { commands });
      selected = select;
      update(next);
    } catch (error) {
      notice = { text: String(error), failed: true };
    }
  }

  function add(shape: (typeof shapes)[number]) {
    const made = addShape(current, shape, part);
    change(made.commands, made.name);
  }

  function duplicate() {
    if (!part) return;
    const made = duplicatePart(current, part);
    change(made.commands, made.name);
  }

  function remove() {
    if (part) change([{ type: "delete_part", name: part.name }], null);
  }

  function hotkey(event: KeyboardEvent) {
    if (event.code === "Escape") return choose(null);
    if (event.code === "Delete") return remove();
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
    {#if !current.parts.length}
      <p class="empty">Add a shape, or ask your AI to make one</p>
    {/if}
  </main>

  <aside class="card" aria-label="Selection">
    {#if part}
      <h2>Part</h2>
      <div class="actions">
        <button title="Make a copy beside this part (Ctrl+D)" onclick={duplicate}>Duplicate</button>
        <button title="Remove this part (Delete)" onclick={remove}>Delete</button>
      </div>
      <dl>
        <dt title="What the part is called">Name</dt>
        <dd>{part.name}</dd>
        <dt title="Where the middle of the part is, in metres. Y is up.">Position</dt>
        <dd class="numbers">
          {#each ["X", "Y", "Z"] as axis, i}
            <span><small>{axis}</small> {+part.position[i].toFixed(3)} m</span>
          {/each}
        </dd>
        <dt title="The material that paints the part">Colour</dt>
        <dd>
          <span class="swatch" style:background={css(part.color)}></span>
          {part.material}
        </dd>
        <dt title="The bone that moves the part">Bone</dt>
        <dd>{part.bone ?? "Not attached"}</dd>
      </dl>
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

  button {
    min-width: 34px;
    min-height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 10px;
    background: var(--raised);
    color: inherit;
    font: inherit;
  }

  button:hover:enabled {
    background: var(--high);
  }

  button:active:enabled {
    background: #383126;
  }

  button:disabled {
    background: transparent;
    color: #6f695f;
  }

  button:focus-visible {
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

  .shapes,
  .actions {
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

  dl {
    margin: 0 8px;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 4px 0 16px;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .numbers {
    display: grid;
    gap: 2px;
  }

  small {
    display: inline-block;
    width: 16px;
    color: var(--muted);
    font-size: inherit;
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
