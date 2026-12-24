<script lang="ts">
  import { clamp, keyAt, sameTime, STEP } from "./animation";
  import type { Clip, Command } from "./document";

  type Props = {
    clips: Clip[];
    clip: Clip | undefined;
    time: number;
    playing: boolean;
    /** Whether there is a skeleton to animate. */
    bones: boolean;
    /** A keyframe or the playhead is under the pointer. */
    dragging: boolean;
    choose: (name: string) => void;
    create: () => void;
    change: (commands: Command[], then?: () => void) => void;
    seek: (time: number) => void;
    play: () => void;
    addKey: () => void;
    removeKey: () => void;
  };
  let {
    clips,
    clip,
    time,
    playing,
    bones,
    dragging = $bindable(),
    choose,
    create,
    change,
    seek,
    play,
    addKey,
    removeKey,
  }: Props = $props();

  let track = $state<HTMLElement>();
  let width = $state(1);
  /** The keyframe being dragged, by where it was and where it would land. */
  let moving = $state.raw<{ from: number; to: number; pressed: number } | null>(null);
  let scrubbing = false;

  const key = $derived(clip && keyAt(clip, time));
  const marks = $derived.by(() => {
    if (!clip) return [];
    const room = Math.max(width / 56, 1);
    const apart = [0.1, 0.25, 0.5, 1, 2, 5, 10, 30, 60].find((s) => clip.length / s <= room) ?? clip.length;
    return Array.from({ length: Math.floor(clip.length / apart + 0.001) + 1 }, (_, i) => +(i * apart).toFixed(2));
  });

  const at = (seconds: number) => `${(seconds / clip!.length) * 100}%`;

  function timeAt(event: PointerEvent) {
    const box = track!.getBoundingClientRect();
    return clamp(((event.clientX - box.left) / box.width) * clip!.length, clip!);
  }

  function press(event: PointerEvent, from?: number) {
    if (event.button !== 0) return;
    event.stopPropagation();
    (document.activeElement as HTMLElement | null)?.blur();
    track!.setPointerCapture(event.pointerId);
    dragging = true;
    if (from === undefined) {
      scrubbing = true;
      seek(timeAt(event));
    } else {
      seek(from);
      moving = { from, to: from, pressed: event.clientX };
    }
  }

  function move(event: PointerEvent) {
    if (scrubbing) seek(timeAt(event));
    // A press that barely moves only chooses the keyframe.
    else if (moving && (moving.to !== moving.from || Math.abs(event.clientX - moving.pressed) > 4)) {
      moving = { ...moving, to: timeAt(event) };
    }
  }

  function release() {
    const moved = moving;
    cancel();
    if (moved && !sameTime(moved.from, moved.to)) {
      change([{ type: "move_keyframe", clip: clip!.name, time: moved.from, new_time: moved.to }], () => seek(moved.to));
    }
  }

  export function cancel() {
    moving = null;
    scrubbing = false;
    dragging = false;
  }

  async function rename(input: HTMLInputElement) {
    const from = clip!.name;
    const to = input.value.trim();
    input.value = from;
    if (to && to !== from) change([{ type: "rename_clip", name: from, new_name: to }], () => choose(to));
  }

  function setLength(input: HTMLInputElement) {
    const length = input.valueAsNumber;
    input.value = String(clip!.length);
    if (length > 0) change([{ type: "set_clip", name: clip!.name, length }]);
  }
</script>

<div class="controls">
  {#if clips.length}
    <select
      title="Choose the clip to work on"
      aria-label="Clip"
      value={clip?.name}
      onchange={(event) => choose(event.currentTarget.value)}
    >
      {#each clips as c (c.name)}
        <option value={c.name}>{c.name}</option>
      {/each}
    </select>
  {/if}
  <button title={bones ? "Make a new movement" : "Add a skeleton first"} disabled={!bones} onclick={create}>
    New clip
  </button>
  {#if clip}
    <input
      class="name"
      title="Rename the clip: type and press Enter"
      aria-label="Clip name"
      value={clip.name}
      spellcheck="false"
      autocomplete="off"
      onchange={(event) => rename(event.currentTarget)}
      onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()}
    />
    <label title="How long the clip lasts, in seconds">
      Length
      <input
        type="number"
        min="0.1"
        step="0.1"
        value={+clip.length.toFixed(2)}
        onchange={(event) => setLength(event.currentTarget)}
      />
      s
    </label>
    <label title="Start again after the end">
      <input
        type="checkbox"
        checked={clip.loop}
        onchange={(event) => change([{ type: "set_clip", name: clip.name, loop: event.currentTarget.checked }])}
      />
      Loop
    </label>
    <button title="Delete this clip" onclick={() => change([{ type: "delete_clip", name: clip.name }])}>
      Delete clip
    </button>
  {/if}
</div>

{#if clip}
  <div class="controls">
    <button class="play" title="Play or pause (Space)" onclick={play}>{playing ? "Pause" : "Play"}</button>
    <output title="Where the playhead is">{time.toFixed(2)} s</output>
    <button title="Keep the pose shown here as a keyframe (K)" disabled={playing || !!key} onclick={addKey}>
      Add keyframe
    </button>
    <button title="Remove the keyframe at the playhead (Delete)" disabled={playing || !key} onclick={removeKey}>
      Delete keyframe
    </button>
    <button
      title={key ? "Swap left and right in this keyframe" : "Go to a keyframe to mirror it"}
      disabled={playing || !key}
      onclick={() => change([{ type: "mirror_keyframe", clip: clip.name, time: key!.time }])}
    >
      Mirror pose
    </button>
  </div>

  <div class="lane">
    <div
      class="track"
      role="slider"
      tabindex="0"
      aria-label="Time"
      aria-valuemin="0"
      aria-valuemax={clip.length}
      aria-valuenow={time}
      title="Click or drag to go to a moment (arrow keys step by {STEP} s)"
      bind:this={track}
      bind:clientWidth={width}
      onpointerdown={(event) => press(event)}
      onpointermove={move}
      onpointerup={release}
      onpointercancel={cancel}
    >
      {#each marks as mark (mark)}
        <span class="mark" style:left={at(mark)}>{mark}</span>
      {/each}
      <span class="playhead" style:left={at(Math.min(time, clip.length))}></span>
      {#each clip.keyframes as k (k.time)}
        <button
          class={["key", { current: key === k }]}
          style:left={at(moving && sameTime(moving.from, k.time) ? moving.to : k.time)}
          title="Keyframe at {+k.time.toFixed(2)} s. Drag to move it."
          aria-label="Keyframe at {+k.time.toFixed(2)} seconds"
          onpointerdown={(event) => press(event, k.time)}
          onclick={(event) => event.detail === 0 && seek(k.time)}
        ></button>
      {/each}
    </div>
  </div>
{:else}
  <p>
    {bones
      ? "A clip is one movement, such as a wave or a walk. Press New clip to start."
      : "Add a skeleton on the right to start animating."}
  </p>
{/if}

<style>
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  label {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    margin: 0 6px;
    color: var(--muted);
  }

  select {
    width: 180px;
  }

  .name {
    width: 140px;
  }

  input[type="number"] {
    width: 76px;
  }

  input[type="checkbox"] {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }

  .play {
    width: 76px;
  }

  output {
    width: 56px;
    text-align: right;
    margin-right: 8px;
  }

  p {
    margin: 0 8px;
    color: var(--muted);
    line-height: 1.5;
  }

  .lane {
    padding: 0 18px;
    border-radius: 10px;
    background: var(--raised);
  }

  .track {
    position: relative;
    height: 56px;
    cursor: pointer;
    touch-action: none;
  }

  .track:focus-visible {
    outline: 2px solid var(--text);
  }

  .mark {
    position: absolute;
    top: 4px;
    bottom: 0;
    color: var(--muted);
    font-size: 11px;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .mark::after {
    content: "";
    position: absolute;
    left: 50%;
    bottom: 0;
    height: 8px;
    border-left: 1px solid #6b6252;
  }

  .playhead {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--accent);
    pointer-events: none;
  }

  button.key {
    position: absolute;
    bottom: 2px;
    width: 34px;
    margin-left: -17px;
    padding: 0;
    background: transparent;
    cursor: grab;
  }

  button.key:hover:enabled,
  button.key:active:enabled {
    background: transparent;
  }

  .key::before {
    content: "";
    position: absolute;
    top: 11px;
    left: 11px;
    width: 12px;
    height: 12px;
    background: var(--muted);
    transform: rotate(45deg);
  }

  .key:hover::before {
    background: var(--text);
  }

  .key.current::before {
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--text);
  }
</style>
