<script lang="ts">
  import GroupField from "./GroupField.svelte";
  import Copy from "@lucide/svelte/icons/copy";
  import Trash from "@lucide/svelte/icons/trash";
  import type { Command, Document, Part, Vector } from "./document";
  import { freeName } from "./parts";

  type Props = {
    document: Document;
    part: Part;
    /** The part as a drag in progress would leave it. */
    shown: Part;
    /** An axis letter is being dragged. */
    dragging: boolean;
    change: (commands: Command[], then?: () => void) => Promise<void>;
    preview: (commands: Command[]) => void;
    commit: (commands: Command[] | null) => void;
    renamed: (from: string, to: string) => void;
    regroup: (group?: string | null) => void;
    duplicate: () => void;
    remove: () => void;
  };
  let { document, part, shown, dragging = $bindable(), change, preview, commit, renamed, regroup, duplicate, remove }: Props =
    $props();

  type Field = "position" | "rotation" | "scale";
  const transform: { field: Field; label: string; tip: string; step: number }[] = [
    { field: "position", label: "Position", tip: "Where the middle of the part is, in metres. Y is up.", step: 0.01 },
    { field: "rotation", label: "Rotation", tip: "How far the part is turned, in degrees", step: 1 },
    { field: "scale", label: "Scale", tip: "How much the part is stretched. 1 is its own size.", step: 0.01 },
  ];
  const axes = ["X", "Y", "Z"];
  const round = (value: number) => +value.toFixed(3);

  function setAxis(field: Field, axis: number, value: number): Command[] {
    const vector: Vector = [...part[field]];
    vector[axis] = value;
    return [{ type: "set_part_transform", name: part.name, [field]: vector }];
  }

  function typed(input: HTMLInputElement, field: Field, axis: number) {
    const value = input.valueAsNumber;
    const old = round(part[field][axis]);
    input.value = String(old);
    // A part with no size along an axis cannot be seen or grabbed.
    if (Number.isFinite(value) && value !== old && !(field === "scale" && !value)) {
      change(setAxis(field, axis, value));
    }
  }

  type Drag = { field: Field; axis: number; step: number; x: number; from: number | null; to: number | null };
  let drag: Drag | null = null;

  function press(event: PointerEvent, field: Field, axis: number, step: number) {
    if (event.button !== 0) return;
    event.preventDefault();
    (window.document.activeElement as HTMLElement | null)?.blur();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drag = { field, axis, step, x: event.clientX, from: null, to: null };
    dragging = true;
  }

  function move(event: PointerEvent) {
    if (!drag) return;
    const travel = event.clientX - drag.x;
    if (drag.from === null && Math.abs(travel) <= 2) return;
    // Read late: the press may have committed a typed value that is still on its way.
    drag.from ??= part[drag.field][drag.axis];
    let to = round(drag.from + travel * drag.step);
    if (drag.field === "scale") {
      // As with the gizmo, a drag must not turn the part inside out.
      const sign = Math.sign(drag.from) || 1;
      to = sign * Math.max(to * sign, 0.05);
    }
    if (to === drag.to) return;
    drag.to = to;
    preview(setAxis(drag.field, drag.axis, to));
  }

  function end(keep: boolean) {
    if (!drag) return;
    const { field, axis, from, to } = drag;
    drag = null;
    dragging = false;
    if (from !== null) commit(keep && to !== null && to !== round(from) ? setAxis(field, axis, to!) : null);
  }

  export function cancel() {
    end(false);
  }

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

  const childrenOf = (bone: string) => document.bones.filter((b) => b.parent === bone);
  const descendants = (bone: string): string[] => childrenOf(bone).flatMap((b) => [b.name, ...descendants(b.name)]);
  /** The bones a part on this one could bend down to. */
  const below = $derived(part.bone ? descendants(part.bone) : []);

  /** As far as the limb goes before it ends or branches. */
  function limbEnd(bone: string): string {
    const next = childrenOf(bone);
    return next.length === 1 ? limbEnd(next[0].name) : bone === part.bone ? (next[0]?.name ?? bone) : bone;
  }

  /** The width typed for a part; the project keeps only the weights it gave. */
  let typedWidth = $state<{ part: string; value: number } | null>(null);
  const width = $derived(typedWidth?.part === part.name ? typedWidth.value : null);

  function bend(end: string, blend: number | null) {
    const bones = [end];
    while (bones[0] !== part.bone) {
      bones.unshift(document.bones.find((b) => b.name === bones[0])!.parent!);
    }
    change([{ type: "bend_part", name: part.name, bones, blend }]);
  }

  function widen(input: HTMLInputElement) {
    const value = input.valueAsNumber;
    typedWidth = value > 0 ? { part: part.name, value } : null;
    bend(part.bends.at(-1)!, value > 0 ? value : null);
  }
</script>

<div class="head">
  <h2>Part</h2>
  <button title="Make a copy beside this part (Ctrl+D)" aria-label="Duplicate" onclick={duplicate}>
    <Copy size={16} strokeWidth={1.75} aria-hidden="true" />
  </button>
  <button title="Remove this part (Delete)" aria-label="Delete" onclick={remove}>
    <Trash size={16} strokeWidth={1.75} aria-hidden="true" />
  </button>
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

  {#each transform as row (row.field)}
    <span class="label" title={row.tip}>{row.label}</span>
    <div class="vector" role="group" aria-label={row.label}>
      {#each axes as axis, i}
        <div class="axis">
          <span
            class="handle"
            title="Drag sideways to change {axis}"
            aria-hidden="true"
            onpointerdown={(event) => press(event, row.field, i, row.step)}
            onpointermove={move}
            onpointerup={() => end(true)}
            onpointercancel={() => end(false)}>{axis}</span
          >
          {#key part.name}
            <input
              type="number"
              step="any"
              aria-label="{row.label} {axis}"
              value={round(shown[row.field][i])}
              onchange={(event) => typed(event.currentTarget, row.field, i)}
              onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()}
            />
          {/key}
        </div>
      {/each}
    </div>
  {/each}

  <span class="label" title="How rounded the part looks and is">Surface</span>
  <div class="pair" role="group" aria-label="Surface">
    <button
      title="Shade the part as rounded. Sharp corners stay crisp."
      aria-pressed={part.smooth !== null}
      onclick={() => change([{ type: "set_part_smooth", name: part.name, smooth: part.smooth === null }])}
    >
      Smooth
    </button>
    <button
      title="Cut every face into smaller ones and round the part off (subdivide)"
      onclick={() => change([{ type: "subdivide_part", name: part.name }])}
    >
      Subdivide
    </button>
  </div>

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

  <GroupField all={document.parts} parts={[part]} {regroup} />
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
  {#if part.bone}
    <button
      class="bend"
      title={below.length
        ? "Make one continuous arm or leg bend at its joints (skin weights)"
        : "Choose a bone with another below it, such as an upper arm or leg"}
      aria-pressed={part.bends.length > 0}
      disabled={!below.length && !part.bends.length}
      onclick={() => (part.bends.length ? attach(part.bone!) : bend(limbEnd(part.bone!), width))}
    >
      Bend smoothly
    </button>
  {/if}
  {#if part.bends.length}
    <label for="bend-end" title="The last bone the part reaches">Bends down to</label>
    <select id="bend-end" value={part.bends.at(-1)} onchange={(event) => bend(event.currentTarget.value, width)}>
      {#each below as bone (bone)}
        <option value={bone}>{bone}</option>
      {/each}
    </select>
    <label for="bend-width" title="How far around each joint the part curves, in metres">Curve length</label>
    <input
      id="bend-width"
      type="number"
      min="0"
      step="0.01"
      placeholder="Automatic"
      title="Longer curves are softer. Leave empty to fit the bones."
      value={width}
      onchange={(event) => widen(event.currentTarget)}
      onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()}
    />
  {/if}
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

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }

  .pair button[aria-pressed="true"],
  .bend[aria-pressed="true"] {
    background: var(--high);
    box-shadow: inset 0 0 0 1px var(--accent);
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

  .vector {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
  }

  .axis {
    display: flex;
    border-radius: 10px;
    background: var(--raised);
  }

  .handle {
    display: grid;
    flex: none;
    place-items: center;
    width: 16px;
    border-radius: 10px 0 0 10px;
    color: var(--muted);
    cursor: ew-resize;
    touch-action: none;
  }

  .handle:hover,
  .handle:active {
    background: var(--high);
    color: var(--text);
  }

  .axis input {
    min-width: 0;
    padding: 0 1px;
    background: transparent;
    appearance: textfield;
  }

  .axis input::-webkit-inner-spin-button {
    appearance: none;
  }

  input:not([type="color"]),
  select {
    width: 100%;
  }

  select:disabled {
    background: transparent;
    color: #8a8378;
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
