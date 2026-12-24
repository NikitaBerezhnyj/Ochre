<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import Trash from "@lucide/svelte/icons/trash";
  import type { Command, Document, Part, Vector } from "./document";
  import GroupField from "./GroupField.svelte";

  type Props = {
    document: Document;
    parts: Part[];
    change: (commands: Command[]) => void;
    regroup: (group?: string | null) => void;
    duplicate: () => void;
    remove: () => void;
  };
  let { document, parts, change, regroup, duplicate, remove }: Props = $props();

  const shared = (of: (part: Part) => string | null) =>
    parts.every((p) => of(p) === of(parts[0])) ? (of(parts[0]) ?? "") : null;
  const material = $derived(shared((p) => p.material));
  const bone = $derived(shared((p) => p.bone));

  const css = (color: Vector) => `rgb(${color.map((c) => Math.round(c * 255)).join(" ")})`;

  const paint = (material: string) =>
    change(parts.map((p) => ({ type: "set_part_material", name: p.name, material })));
  const attach = (bone: string) =>
    change(parts.map((p) => ({ type: "set_part_bone", name: p.name, bone: bone || null })));
</script>

<div class="head">
  <h2>{parts.length} parts</h2>
  <button title="Make copies beside these parts (Ctrl+D)" aria-label="Duplicate" onclick={duplicate}>
    <Copy size={16} strokeWidth={1.75} aria-hidden="true" />
  </button>
  <button title="Remove these parts (Delete)" aria-label="Delete" onclick={remove}>
    <Trash size={16} strokeWidth={1.75} aria-hidden="true" />
  </button>
</div>

<div class="fields">
  <p>Move, turn or resize them together with the arrows in the view.</p>

  <GroupField all={document.parts} {parts} {regroup} />

  <span class="label" title="Paint all of them with one material">Colour</span>
  <div class="swatches" role="group" aria-label="Colours of this project">
    {#each document.materials as m (m.name)}
      <button
        class="swatch"
        title="Paint with {m.name}"
        aria-label={m.name}
        aria-pressed={m.name === material}
        style:background={css(m.color)}
        onclick={() => paint(m.name)}
      ></button>
    {/each}
  </div>

  <label for="group-bone" title="The bone that moves these parts">Bone</label>
  <select
    id="group-bone"
    title="Choose the bone that moves these parts"
    disabled={!document.bones.length}
    value={bone}
    onchange={(event) => attach(event.currentTarget.value)}
  >
    <option value="">Not attached</option>
    {#each document.bones as b (b.name)}
      <option value={b.name}>{b.name}</option>
    {/each}
  </select>
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0 8px;
  }

  h2 {
    margin: 0 auto 0 0;
    font-size: 15px;
    font-weight: 600;
  }

  .head button {
    display: grid;
    place-items: center;
    padding: 0;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px 8px 0;
  }

  label,
  .label {
    margin-top: 10px;
    color: var(--muted);
  }

  p {
    margin: 0;
    color: var(--muted);
    line-height: 1.5;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .swatch {
    width: 34px;
    padding: 0;
    box-shadow: inset 0 0 0 1px rgb(243 240 234 / 0.25);
  }

  .swatch:hover:enabled {
    box-shadow: inset 0 0 0 2px var(--text);
  }

  .swatch[aria-pressed="true"] {
    box-shadow:
      inset 0 0 0 2px var(--accent),
      inset 0 0 0 4px var(--ground);
  }

  select {
    width: 100%;
  }
</style>
