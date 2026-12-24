<script lang="ts">
  import type { Brush } from "./brush";
  import type { Command, Part, Vector } from "./document";

  type Props = {
    brush: Brush;
    /** The part painted or chosen last, which the whole-part buttons act on. */
    part: Part | undefined;
    change: (commands: Command[]) => void;
  };
  let { brush = $bindable(), part, change }: Props = $props();

  const modes: { mode: Brush["mode"]; label: string; tip: string }[] = [
    { mode: "brush", label: "Brush", tip: "Draw on a part with a round brush" },
    { mode: "fill", label: "Fill", tip: "Colour whole faces" },
    { mode: "erase", label: "Erase", tip: "Rub paint off, so the part's own colour shows again" },
  ];
  const colours = ["#111111", "#ffffff", "#8c8c8c", "#c0392b", "#e8a33d", "#4f8a3c", "#2f6fb0", "#e89aa0"];

  const hex = (color: Vector) => "#" + color.map((c) => Math.round(c * 255).toString(16).padStart(2, "0")).join("");
  const fromHex = (value: string) => [1, 3, 5].map((i) => +(parseInt(value.slice(i, i + 2), 16) / 255).toFixed(4)) as Vector;

  const set = (changes: Partial<Brush>) => (brush = { ...brush, ...changes });
</script>

<h2>Paint</h2>
<div class="fields">
  <div class="modes" role="group" aria-label="How to paint">
    {#each modes as m (m.mode)}
      <button title={m.tip} aria-pressed={brush.mode === m.mode} onclick={() => set({ mode: m.mode })}>{m.label}</button>
    {/each}
  </div>

  {#if brush.mode !== "erase"}
    <span class="label">Colour</span>
    <div class="swatches" role="group" aria-label="Paint colours">
      {#each colours as colour (colour)}
        <button
          class="swatch"
          title="Paint with {colour}"
          aria-label={colour}
          aria-pressed={hex(brush.color) === colour}
          style:background={colour}
          onclick={() => set({ color: fromHex(colour) })}
        ></button>
      {/each}
    </div>
    <label class="picker" title="Choose any colour">
      <input type="color" value={hex(brush.color)} oninput={(event) => set({ color: fromHex(event.currentTarget.value) })} />
      <span>Any colour</span>
    </label>
  {/if}

  {#if brush.mode !== "fill"}
    <label for="brush-size" title="How wide the brush is">Size <output>{+(brush.radius * 200).toFixed(1)} cm</output></label>
    <input
      id="brush-size"
      type="range"
      min="0.5"
      max="50"
      step="0.5"
      value={brush.radius * 200}
      oninput={(event) => set({ radius: event.currentTarget.valueAsNumber / 200 })}
    />
    <label for="brush-softness" title="How much the edge of the brush fades out">
      Softness <output>{Math.round(brush.softness * 100)}%</output>
    </label>
    <input
      id="brush-softness"
      type="range"
      min="0"
      max="100"
      step="5"
      value={brush.softness * 100}
      oninput={(event) => set({ softness: event.currentTarget.valueAsNumber / 100 })}
    />
  {/if}

  {#if part}
    <span class="label">{part.name}</span>
    {#if brush.mode !== "erase"}
      <button
        title="Colour all of this part at once"
        onclick={() => change([{ type: "paint_fill", name: part.name, color: brush.color }])}
      >
        Fill whole part
      </button>
    {/if}
    <button
      title="Take all paint off this part"
      disabled={!part.paint}
      onclick={() => change([{ type: "clear_paint", name: part.name }])}
    >
      Remove all paint
    </button>
  {/if}
</div>

<style>
  h2 {
    margin: 0 8px 8px;
    font-size: 15px;
    font-weight: 600;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 8px;
  }

  .modes {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }

  .modes button {
    padding: 0;
  }

  .modes button[aria-pressed="true"] {
    background: var(--high);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .label,
  label:not(.picker) {
    display: flex;
    justify-content: space-between;
    margin-top: 10px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  output {
    color: var(--text);
  }

  .swatches {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 6px;
  }

  .swatch {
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
    color: var(--muted);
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

  input[type="range"] {
    width: 100%;
    min-height: 34px;
    margin: 0;
    padding: 0;
    background: transparent;
    accent-color: var(--text);
  }
</style>
