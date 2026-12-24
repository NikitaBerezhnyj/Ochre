<script lang="ts">
  import type { Command, Document, Part, Vector } from "./document";
  import { freeName } from "./parts";

  type Props = {
    document: Document;
    part: Part;
    change: (commands: Command[], then?: () => void) => Promise<void>;
    preview: (commands: Command[]) => void;
    renamed: (from: string, to: string) => void;
    duplicate: () => void;
    remove: () => void;
  };
  let { document, part, change, preview, renamed, duplicate, remove }: Props = $props();

  const others = $derived(document.parts.filter((p) => p.material === part.material).length - 1);

  function css(color: Vector) {
    return `rgb(${color.map((c) => Math.round(c * 255)).join(" ")})`;
  }

  function hex(color: Vector) {
    return "#" + color.map((c) => Math.round(c * 255).toString(16).padStart(2, "0")).join("");
  }

  function fromHex(value: string) {
    return [1, 3, 5].map((i) => +(parseInt(value.slice(i, i + 2), 16) / 255).toFixed(4));
  }

  async function rename(input: HTMLInputElement) {
    const from = input.dataset.part!;
    const to = input.value.trim();
    if (to && to !== from) {
      await change([{ type: "rename_part", name: from, new_name: to }], () => renamed(from, to));
    }
    // A refused or empty name leaves the old one.
    input.value = input.dataset.part!;
  }

  const recolour = (value: string): Command[] => [
    { type: "set_material", name: part.material, color: fromHex(value) },
  ];

  function paint(material: string) {
    if (material !== part.material) change([{ type: "set_part_material", name: part.name, material }]);
  }

  function newColour() {
    const name = freeName("Colour 1", document.materials);
    change([
      { type: "duplicate_material", name: part.material, new_name: name },
      { type: "set_part_material", name: part.name, material: name },
    ]);
  }

  function attach(bone: string) {
    change([{ type: "set_part_bone", name: part.name, bone: bone || null }]);
  }
</script>

<h2>Part</h2>
<div class="actions">
  <button title="Make a copy beside this part (Ctrl+D)" onclick={duplicate}>Duplicate</button>
  <button title="Remove this part (Delete)" onclick={remove}>Delete</button>
</div>

<div class="fields">
  <label for="part-name" title="What the part is called">Name</label>
  {#key part.name}
    <input
      id="part-name"
      title="Type a new name and press Enter"
      data-part={part.name}
      value={part.name}
      spellcheck="false"
      autocomplete="off"
      onchange={(event) => rename(event.currentTarget)}
      onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()}
    />
  {/key}

  <span class="label" title="Where the middle of the part is, in metres. Y is up.">Position</span>
  <p class="numbers">
    {#each ["X", "Y", "Z"] as axis, i}
      <span><small>{axis}</small> {+part.position[i].toFixed(3)} m</span>
    {/each}
  </p>

  <span class="label" title="The material that paints the part">Colour</span>
  <div class="swatches" role="group" aria-label="Colours of this project">
    {#each document.materials as material (material.name)}
      <button
        class="swatch"
        title="Paint with {material.name}"
        aria-label={material.name}
        aria-pressed={material.name === part.material}
        style:background={css(material.color)}
        onclick={() => paint(material.name)}
      ></button>
    {/each}
  </div>
  <label class="picker" title="Change the colour itself. Every part painted with it changes.">
    <input
      type="color"
      value={hex(part.color)}
      oninput={(event) => preview(recolour(event.currentTarget.value))}
      onchange={(event) => change(recolour(event.currentTarget.value))}
    />
    <span>{part.material}</span>
  </label>
  {#if others > 0}
    <p>Changing it also colours {others} other {others === 1 ? "part" : "parts"}.</p>
  {/if}
  <button title="Give this part a colour of its own" onclick={newColour}>New colour</button>

  <label for="part-bone" title="The bone that moves the part">Bone</label>
  <select
    id="part-bone"
    title="Choose the bone that moves this part"
    disabled={!document.bones.length}
    value={part.bone ?? ""}
    onchange={(event) => attach(event.currentTarget.value)}
  >
    <option value="">Not attached</option>
    {#each document.bones as bone (bone.name)}
      <option value={bone.name}>{bone.name}</option>
    {/each}
  </select>
  {#if !document.bones.length}
    <p>This project has no bones yet.</p>
  {/if}
</div>

<style>
  h2 {
    margin: 0 8px 8px;
    font-size: 15px;
    font-weight: 600;
  }

  .actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    margin: 0 8px 16px;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 8px;
  }

  label:not(.picker),
  .label {
    margin-top: 10px;
    color: var(--muted);
  }

  p {
    margin: 0;
    color: var(--muted);
    line-height: 1.5;
  }

  .numbers {
    display: grid;
    color: var(--text);
    user-select: text;
  }

  small {
    display: inline-block;
    width: 16px;
    color: var(--muted);
    font-size: inherit;
  }

  input:not([type="color"]),
  select {
    box-sizing: border-box;
    width: 100%;
    min-height: 34px;
    padding: 0 10px;
    border: 0;
    border-radius: 10px;
    background: var(--raised);
    color: inherit;
    font: inherit;
    user-select: text;
  }

  select:disabled {
    background: transparent;
    color: #8a8378;
  }

  input:focus-visible,
  select:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: -2px;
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

  .picker {
    display: flex;
    align-items: center;
    gap: 10px;
    overflow-wrap: anywhere;
  }

  input[type="color"] {
    flex: none;
    width: 56px;
    height: 34px;
    padding: 3px;
    border: 0;
    border-radius: 10px;
    background: var(--raised);
  }

  input[type="color"]::-webkit-color-swatch-wrapper {
    padding: 0;
  }

  input[type="color"]::-webkit-color-swatch {
    border: 0;
    border-radius: 8px;
  }
</style>
